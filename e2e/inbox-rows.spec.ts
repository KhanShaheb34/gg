// The Pull requests page's rows and its pull request's page, as they behave: a selection that
// shows only while the list has the focus, back and forward, the row's Open in browser and pin,
// the state each icon says (colour and words), headings laid out evenly, a merged pull request's
// page, the files when the details cannot be read, rows grouped by repository, each row's comment
// count (in its own slot: lined up, nothing moving on hover, kept at the smallest window). Against the real
// core and the devserver's fake gh (never the real one, never the network).
import type { Page } from "@playwright/test";
import { expect, test, type GG } from "./fixtures";
import { MIX, replyFiles, replyInbox, replyDetails, type Node } from "./inboxData";
import { answer, threads, view } from "./prDetailsData";

test.use({ viewport: { width: 1180, height: 820 }, ggDevserverArgs: ["--pr-details-every-ms", "0"] });

const DAY = 24 * 60;
const button = (page: Page) => page.getByTestId("inbox-button");
const row = (page: Page, key: string) => page.locator(`[data-testid="inbox-pr"][data-key="${key}"]`);
const list = (page: Page) => page.getByRole("listbox", { name: "Pull requests" });
const selected = (page: Page) => page.locator('[data-testid="inbox-pr"][aria-selected="true"]');

async function openPage(gg: GG) {
  await gg.page.goto("/");
  await expect(gg.page.getByTestId("welcome")).toBeVisible();
  await button(gg.page).click();
  await expect(gg.page.getByTestId("inbox")).toBeVisible();
}

test("the selection shows only while the list has the focus: Escape or a click on no row puts it away, the keys go on from it", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  await openPage(gg);
  // Focus selects the first; ↓ is the second.
  await list(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(selected(page)).toHaveAttribute("data-key", "github.com/octo/cat#29");
  // A click on the page's header (no row): gone.
  await page.locator("#inbox-title").click();
  await expect(selected(page)).toHaveCount(0);
  await expect(list(page)).not.toHaveAttribute("aria-activedescendant");
  // Back in the list, the keys go on from where it was.
  await list(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(selected(page)).toHaveAttribute("data-key", "github.com/hub/dog#42");
  // Escape: gone, the focus kept; ↓ goes on.
  await page.keyboard.press("Escape");
  await expect(selected(page)).toHaveCount(0);
  await expect(list(page)).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(selected(page)).toHaveAttribute("data-key", "github.com/hub/owl#7");
});

test("back and forward: ⌘[ and ⌘← to the list, ⌘] and ⌘→ to the page just left; not in a reply box; the back button an icon", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  answer(gg, 42, view(42, { comments: [], reviews: [] }), threads([{ id: "PRRT_x", path: "a.ts", line: 1, comments: [{ id: "c1", login: "ada", body: "Why?", minutesAgo: 5 }] }]));
  await openPage(gg);
  await row(page, "github.com/hub/dog#42").click();
  const back = page.getByTestId("inbox-back");
  await expect(back).toHaveText("");
  await expect(back).toHaveAttribute("aria-label", "Back to pull requests");
  await expect(back).toHaveAttribute("title", /^Back to pull requests \(Esc, (⌘\[ or ⌘←|Ctrl\+\[ or Ctrl\+←)\)$/);
  const prPage = page.getByTestId("inbox-pr-page");
  await page.keyboard.press("ControlOrMeta+BracketLeft");
  await expect(prPage).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+BracketRight");
  await expect(page.getByTestId("pr-view-title")).toHaveText("Speed up the search index");
  await page.keyboard.press("ControlOrMeta+ArrowLeft");
  await expect(prPage).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+ArrowRight");
  await expect(prPage).toBeVisible();
  // In the reply box ⌘← moves the caret: the page stays.
  const field = page.getByTestId("pr-reply-box-field");
  await field.click();
  await field.fill("Because");
  await page.keyboard.press("ControlOrMeta+ArrowLeft");
  await expect(prPage).toBeVisible();
  // Another pull request opened from the list: nothing to go forward to after.
  await back.click();
  await page.keyboard.press("ControlOrMeta+ArrowRight");
  await expect(prPage).toBeVisible();
});

test("a row's Open in browser (beside its pin, its room kept), its menu and O open its page, nothing else", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  await openPage(gg);
  const r = row(page, "github.com/hub/dog#42");
  const open = r.getByTestId("inbox-open-browser");
  const pin = r.getByTestId("inbox-pin");
  await expect(open).toHaveAttribute("aria-label", "Open in browser");
  // Hidden but there: the review chip sits where it will be on hover.
  const chipBefore = (await r.getByTestId("inbox-review").boundingBox())!;
  await r.hover();
  await expect(open).toHaveCSS("opacity", "1");
  expect((await r.getByTestId("inbox-review").boundingBox())!.x).toBe(chipBefore.x);
  // Left of the pin.
  expect((await open.boundingBox())!.x).toBeLessThan((await pin.boundingBox())!.x);
  await open.click();
  await expect.poll(() => gg.launches().filter((l) => l.includes("https://github.com/hub/dog/pull/42")).length).toBe(1);
  await expect(page.getByTestId("inbox-pr-page")).toHaveCount(0);
  await expect(selected(page)).toHaveCount(0);
  // The menu, and O on the one selected.
  await r.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Open in browser" }).click();
  await expect.poll(() => gg.launches().filter((l) => l.includes("https://github.com/hub/dog/pull/42")).length).toBe(2);
  await list(page).focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("o");
  await expect.poll(() => gg.launches().filter((l) => l.includes("https://github.com/octo/cat/pull/31")).length).toBe(1);
  await expect(page.getByTestId("inbox-pr-page")).toHaveCount(0);
  await expect(selected(page)).toHaveAttribute("data-key", "github.com/octo/cat#31");
});

test("each row's icon says its state by colour and words; by status, the same rules; by repository, rows leave out the repository", async ({ gg }) => {
  const { page } = gg;
  const at = { minutesAgo: 30 };
  const nodes: Node[] = [
    { number: 1, title: "Failing", checks: "FAILURE", review: null, ...at },
    { number: 2, title: "Conflict", checks: "SUCCESS", review: null, conflict: true, ...at },
    { number: 3, title: "Changes", checks: "SUCCESS", review: "CHANGES_REQUESTED", ...at },
    { number: 4, title: "Running", checks: "PENDING", review: "APPROVED", ...at },
    { number: 5, title: "Passing", checks: "SUCCESS", review: "REVIEW_REQUIRED", ...at },
    { number: 6, title: "Nothing", checks: null, review: null, ...at },
    { number: 7, title: "Draft", checks: "FAILURE", review: null, draft: true, ...at },
  ];
  replyInbox(gg, { review: nodes });
  replyDetails(gg, nodes);
  await openPage(gg);
  const want: [number, string, string][] = [
    [1, "danger", "Checks failing"],
    [2, "danger", "Merge conflict"],
    [3, "danger", "Changes requested"],
    [4, "warning", "Checks running"],
    [5, "success", "Checks passing"],
    [6, "neutral", "Open · no checks"],
    [7, "muted", "Draft · checks failing"],
  ];
  for (const [n, tone, label] of want) {
    const icon = row(page, `github.com/octo/cat#${n}`).getByTestId("inbox-state-icon");
    await expect(icon).toHaveAttribute("data-tone", tone);
    await expect(icon).toHaveAttribute("title", label);
  }
  // The unread dot shows on every colour.
  await page.getByTestId("inbox-group-by").getByRole("radio", { name: "Status" }).click();
  await expect(page.getByTestId("inbox-group")).toHaveText([/Needs attention\s*3/, /Checks running\s*1/, /Checks passing\s*1/, /No checks\s*1/, /Drafts\s*1/]);
  await page.getByTestId("inbox-group-by").getByRole("radio", { name: "Repository" }).click();
  await expect(page.getByTestId("inbox-group").first()).toContainText("octo/cat");
  await expect(row(page, "github.com/octo/cat#1").locator(".repo")).toHaveCount(0);
  await expect(row(page, "github.com/octo/cat#1").locator(".number")).toHaveText("#1");
});

test("a folding heading's highlight is centred on its words, as a plain heading's are laid out", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, { mine: [{ number: 1, minutesAgo: 60 }, { number: 2, minutesAgo: 45 * DAY }] });
  await openPage(gg);
  const fold = page.locator('[data-testid="inbox-group"][data-group="older"]');
  await fold.hover();
  for (const head of [fold, page.locator('[data-testid="inbox-group"][data-group="mine"]')]) {
    const box = (await head.boundingBox())!;
    const words = (await head.locator("h2").boundingBox())!;
    expect(Math.abs(words.y + words.height / 2 - (box.y + box.height / 2))).toBeLessThanOrEqual(1);
  }
  const chevron = (await fold.locator(".chevron").boundingBox())!;
  const box = (await fold.boundingBox())!;
  expect(Math.abs(chevron.y + chevron.height / 2 - (box.y + box.height / 2))).toBeLessThanOrEqual(1.5);
  // Its words where a plain heading's are.
  const plain = (await page.locator('[data-testid="inbox-group"][data-group="mine"] h2').boundingBox())!;
  expect(Math.abs((await fold.locator("h2").boundingBox())!.x - plain.x)).toBeLessThanOrEqual(1);
});

test("a pull request's page: the pin an icon, a merged pinned one says Merged, the files shown when the details cannot be read", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, { review: [{ number: 3, repo: "hub/dog" }, { number: 4, repo: "hub/dog" }] });
  gg.gh.reply("pr-view-3", 1, "", "HTTP 502: Bad gateway");
  replyFiles(gg, 3, [[{ filename: "a.ts", status: "modified", additions: 1, deletions: 0, changes: 1, patch: "@@" }]]);
  answer(gg, 4, view(4, { state: "MERGED", comments: [], reviews: [] }));
  replyFiles(gg, 4, [[]]);
  await openPage(gg);
  await row(page, "github.com/hub/dog#3").click();
  await expect(page.getByTestId("pr-details-failed")).toBeVisible();
  await expect(page.getByTestId("pr-file")).toHaveCount(1);
  const pin = page.getByTestId("inbox-pr-pin");
  await expect(pin).toHaveText("");
  await expect(pin).toHaveAttribute("aria-label", "Pin to top");
  await expect(pin).toHaveAttribute("aria-pressed", "false");
  await pin.click();
  await expect(pin).toHaveAttribute("aria-pressed", "true");
  await expect(pin).toHaveAttribute("aria-label", "Unpin");
  await page.getByTestId("inbox-back").click();
  await row(page, "github.com/hub/dog#4").click();
  await expect(page.getByTestId("pr-state")).toHaveAttribute("data-state", "merged");
  await expect(page.getByTestId("pr-state")).toHaveText("Merged");
});

test("a pull request's page whose details give a state gg does not know keeps the list's: closed stays Closed", async ({ gg }) => {
  const { page } = gg;
  const shut: Node = { number: 5, repo: "hub/dog", state: "CLOSED" };
  replyInbox(gg, { review: [shut] });
  replyDetails(gg, [shut]);
  answer(gg, 5, view(5, { state: "SOMETHING_NEW", comments: [], reviews: [] }));
  replyFiles(gg, 5, [[]]);
  await openPage(gg);
  await expect(row(page, "github.com/hub/dog#5").locator("[data-state]")).toHaveAttribute("data-state", "closed");
  await row(page, "github.com/hub/dog#5").click();
  await expect(page.getByTestId("pr-merge-status")).toBeVisible();
  await expect(page.getByTestId("pr-state")).toHaveAttribute("data-state", "closed");
  await expect(page.getByTestId("pr-state")).toHaveText("Closed");
});

test("a row says how many comments it has (GitHub's count, 999+ past 999), nothing for none; in its own slot, so nothing moves on hover, in every grouping", async ({ gg }) => {
  const { page } = gg;
  const nodes: Node[] = [
    { number: 1, title: "Three comments", comments: 3, minutesAgo: 10 },
    { number: 2, title: "Quiet one", comments: 0, minutesAgo: 20 },
    // GitHub's count takes in review comments: more than the conversation's.
    { number: 3, repo: "hub/dog", title: "Forty-seven comments", comments: 5, totalComments: 47, minutesAgo: 30 },
    { number: 4, repo: "hub/dog", title: "Very busy", comments: 900, totalComments: 1200, minutesAgo: 40 },
    // GitHub did not say its count: the conversation's.
    { number: 5, title: "Count not said", comments: 2, totalComments: null, minutesAgo: 50 },
    { number: 6, title: "One comment", comments: 1, minutesAgo: 60 },
    { number: 7, repo: "hub/owl", title: "Old and quiet", comments: 5, totalComments: 12, minutesAgo: 40 * DAY },
  ].map((n) => ({ ...n, lean: true }));
  replyInbox(gg, { review: nodes });
  replyDetails(gg, nodes);
  await openPage(gg);
  const count = (n: number, repo = "octo/cat") => row(page, `github.com/${repo}#${n}`).getByTestId("inbox-comments");
  // The details' answer brings them.
  await expect(count(1)).toHaveText("3");
  const want: [number, string, string, string][] = [
    [1, "octo/cat", "3", "3 comments"],
    [3, "hub/dog", "47", "47 comments"],
    [4, "hub/dog", "999+", "1,200 comments"],
    [5, "octo/cat", "2", "2 comments"],
    [6, "octo/cat", "1", "1 comment"],
  ];
  for (const [n, repo, text, label] of want) {
    const c = count(n, repo);
    await expect(c).toHaveText(text);
    await expect(c).toHaveAttribute("title", label);
    // Said as words, not a button and not a stop for Tab.
    await expect(row(page, `github.com/${repo}#${n}`).getByRole("img", { name: label })).toBeVisible();
    await expect(c).not.toHaveAttribute("tabindex");
    await expect(row(page, `github.com/${repo}#${n}`)).toHaveAttribute("aria-label", new RegExp(`, ${label}(,|$)`));
  }
  await expect(row(page, "github.com/octo/cat#1").getByRole("button", { name: /comment/ })).toHaveCount(0);
  // None: nothing, not a 0; its slot is there all the same.
  await expect(count(2)).toHaveCount(0);
  await expect(row(page, "github.com/octo/cat#2").getByTestId("inbox-comments-slot")).toHaveText("");
  await expect(row(page, "github.com/octo/cat#2")).not.toHaveAttribute("aria-label", /comment/);

  // Lined up down the list: every count's right edge at one place, left of the row's buttons.
  const rightOf = async (n: number, repo = "octo/cat") => {
    const b = (await count(n, repo).boundingBox())!;
    return b.x + b.width;
  };
  const edge = await rightOf(1);
  for (const [n, repo] of [[3, "hub/dog"], [4, "hub/dog"], [6, "octo/cat"]] as const) expect(Math.abs((await rightOf(n, repo)) - edge)).toBeLessThanOrEqual(0.5);
  const open = (await row(page, "github.com/octo/cat#1").getByTestId("inbox-open-browser").boundingBox())!;
  expect(edge).toBeLessThanOrEqual(open.x);
  // Its middle on the row's.
  const r1 = (await row(page, "github.com/octo/cat#1").boundingBox())!;
  const c1 = (await count(1).boundingBox())!;
  expect(Math.abs(c1.y + c1.height / 2 - (r1.y + r1.height / 2))).toBeLessThanOrEqual(1);

  // Hovered: the buttons show beside it, and nothing moves.
  for (const [n, repo] of [[1, "octo/cat"], [4, "hub/dog"], [2, "octo/cat"]] as const) {
    const r = row(page, `github.com/${repo}#${n}`);
    await page.mouse.move(2, 2);
    const title = (await r.locator(".title").boundingBox())!;
    const meta = (await r.locator(".meta").boundingBox())!;
    const slot = (await r.getByTestId("inbox-comments-slot").boundingBox())!;
    await r.hover();
    await expect(r.getByTestId("inbox-open-browser")).toHaveCSS("opacity", "1");
    expect(await r.locator(".title").boundingBox()).toEqual(title);
    expect(await r.locator(".meta").boundingBox()).toEqual(meta);
    expect(await r.getByTestId("inbox-comments-slot").boundingBox()).toEqual(slot);
  }

  // Pinned, by repository, by status, and in the folded older ones: there too.
  await row(page, "github.com/hub/dog#3").hover();
  await row(page, "github.com/hub/dog#3").getByTestId("inbox-pin").click();
  await expect(page.locator('[data-testid="inbox-group"][data-group="pinned"]')).toBeVisible();
  await expect(count(3, "hub/dog")).toHaveText("47");
  const older = page.locator('[data-testid="inbox-group"][data-group="older"]');
  await older.click();
  await expect(count(7, "hub/owl")).toHaveText("12");
  for (const by of ["Repository", "Status"]) {
    await page.getByTestId("inbox-group-by").getByRole("radio", { name: by }).click();
    await expect(count(3, "hub/dog")).toHaveText("47");
    await expect(count(4, "hub/dog")).toHaveText("999+");
    await expect(count(2)).toHaveCount(0);
  }
});

test("at the window's smallest the title is cut before the comment count goes", async ({ gg }) => {
  const { page } = gg;
  await page.setViewportSize({ width: 800, height: 500 });
  const long = "Rework how the settings file is read, cached, watched for changes and written back so that two windows never overwrite each other";
  const nodes: Node[] = [
    { number: 1, title: long, comments: 3, totalComments: 1200, review: "CHANGES_REQUESTED", minutesAgo: 10, lean: true },
    { number: 2, title: "Short", comments: 4, review: "APPROVED", minutesAgo: 20, lean: true },
  ];
  replyInbox(gg, { review: nodes });
  replyDetails(gg, nodes);
  await openPage(gg);
  const r = row(page, "github.com/octo/cat#1");
  await expect(r.getByTestId("inbox-comments")).toHaveText("999+");
  await expect(r.getByTestId("inbox-comments")).toBeInViewport({ ratio: 1 });
  // Cut: the title is wider than its room.
  expect(await r.locator(".title").evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  // The whole count shows, inside its slot, inside the row.
  const c = (await r.getByTestId("inbox-comments").boundingBox())!;
  const slot = (await r.getByTestId("inbox-comments-slot").boundingBox())!;
  const box = (await r.boundingBox())!;
  expect(c.x).toBeGreaterThanOrEqual(slot.x - 0.5);
  expect(c.x + c.width).toBeLessThanOrEqual(slot.x + slot.width + 0.5);
  expect(slot.x + slot.width).toBeLessThanOrEqual(box.x + box.width);
  // The title stops before the review chip, the chip before the count.
  const title = (await r.locator(".title").boundingBox())!;
  const chip = (await r.getByTestId("inbox-review").boundingBox())!;
  expect(title.x + title.width).toBeLessThanOrEqual(chip.x);
  expect(chip.x + chip.width).toBeLessThanOrEqual(slot.x);
});
