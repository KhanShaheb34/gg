// Where the keyboard focus goes when what had it goes away: never to nothing (`<body>`). After a
// tab change, the Pull requests page opened and left, a shortcut pressed with a menu open; a
// pull request's page opens on its own scrolling region (not Back); Escape in a reply or comment
// box goes to its thread or section, the draft kept, and the next Escape does what the page
// does; a dialog never opens on a checkbox.
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";
import { MIX, replyInbox } from "./inboxData";
import { answer, comment, threads, view } from "./prDetailsData";

test.use({ viewport: { width: 1180, height: 820 }, ggDevserverArgs: ["--pr-details-every-ms", "0"] });

const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });
const focused = (page: Page) =>
  page.evaluate(() => {
    const el = document.activeElement;
    if (!el || el === document.body) return "body";
    return el.getAttribute("data-testid") ?? el.getAttribute("aria-label") ?? el.tagName;
  });

async function open(gg: GG, name: string) {
  const { page } = gg;
  const dir = gg.repoPath(name);
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(grid(page).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

test("after a tab change and the Pull requests page opened and left, the focus is never on nothing", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  await page.goto("/");
  await open(gg, "small");
  await open(gg, "details");
  await grid(page).focus();

  // ⌘1 from the graph: the other tab's graph has it.
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.getByRole("tab", { name: "small", exact: true })).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => focused(page)).toBe("Commits");
  // ⌘W: the tab left has its graph focused.
  await page.keyboard.press("ControlOrMeta+w");
  await expect(page.getByRole("tab", { name: "small", exact: true })).toHaveCount(0);
  await expect.poll(() => focused(page)).toBe("Commits");

  // The Pull requests page: its list takes the focus; the keys work at once.
  await page.keyboard.press("ControlOrMeta+Shift+I");
  await expect(page.getByTestId("inbox")).toBeVisible();
  await expect(page.getByRole("listbox", { name: "Pull requests" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("listbox", { name: "Pull requests" })).toHaveAttribute("aria-activedescendant", /inbox-item-/);
  // Back: the graph has it again.
  await page.keyboard.press("ControlOrMeta+Shift+I");
  await expect(page.getByTestId("inbox")).toHaveCount(0);
  await expect.poll(() => focused(page)).toBe("Commits");
});

test("a shortcut pressed with a menu open leaves the focus where the menu came from", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(gg, "small");
  await grid(page).focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Shift+F10");
  await expect(page.getByRole("menu")).toBeVisible();
  // Fetch's shortcut (which moves the focus nowhere): the menu goes, the graph has the focus.
  await page.keyboard.press("ControlOrMeta+Shift+F");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect.poll(() => focused(page)).toBe("Commits");
  // The command log's, which takes the focus itself: there, not nowhere.
  await page.keyboard.press("Shift+F10");
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Shift+L");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect.poll(() => focused(page)).not.toBe("body");
});

test("a pull request's page opens on its own region; Escape in a box goes to its thread, the draft kept, then back to the list", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  const parser = {
    id: "PRRT_parser",
    path: "src/parser.ts",
    line: 42,
    comments: [{ id: "c1", login: "ada", body: "This loses the position.", minutesAgo: 80 }],
  };
  answer(gg, 42, view(42, { comments: [comment("1", "ada", "Thanks for this.", 90)], reviews: [] }), threads([parser]));
  await page.goto("/");
  await page.keyboard.press("ControlOrMeta+Shift+I");
  const list = page.getByRole("listbox", { name: "Pull requests" });
  await expect(list).toBeFocused();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  await expect(page.getByTestId("inbox-pr-page")).toBeVisible();
  // On the page's region, not Back: Space scrolls, it does not go back.
  await expect(page.getByTestId("inbox-pr-scroll")).toBeFocused();
  await page.keyboard.press("Space");
  await expect(page.getByTestId("inbox-pr-page")).toBeVisible();

  // A reply half written, then Escape: its thread has the focus, the draft stays.
  const t = page.locator('[data-testid="pr-comment"][data-kind="thread"]', { hasText: "parser.ts" });
  const field = t.getByTestId("pr-reply-box-field");
  await field.click();
  await page.keyboard.type("Half a reply");
  await page.keyboard.press("Escape");
  await expect(t).toBeFocused();
  await expect(field).toHaveValue("Half a reply");
  await expect(page.getByTestId("inbox-pr-page")).toBeVisible();
  // The comment box: Escape goes to the Comments section.
  const commentField = page.getByTestId("pr-comment-box-field");
  await commentField.click();
  await page.keyboard.type("Half a comment");
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("pr-comments")).toBeFocused();
  // The next Escape does what the page does: back to the list.
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("inbox-pr-page")).toHaveCount(0);
  await expect(list).toBeFocused();
});

test("a dialog never opens on a checkbox", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(gg, "small");
  // Cherry-pick (a checkbox, no field): on its button.
  await grid(page).locator('[role="row"]', { hasText: "Fix typo 2" }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Cherry-pick…" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect.poll(() => page.evaluate(() => (document.activeElement as HTMLInputElement | null)?.type)).not.toBe("checkbox");
  await expect(dialog.getByRole("button", { name: "Cherry-pick" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  // Merge (only checkboxes): not on one either.
  await grid(page).locator('.ref[data-ref="fix/typo"]').first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Merge fix/typo into main…" }).click();
  await expect(dialog).toBeVisible();
  await expect.poll(() => page.evaluate(() => (document.activeElement as HTMLInputElement | null)?.type)).not.toBe("checkbox");
});

test("a notice reached with F6 and dismissed hands the focus on, never to nothing", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(gg, "small");
  await page.evaluate(async () => {
    const { toast } = await import("/src/lib/state/app.svelte.ts");
    toast("info", "First thing");
    toast("info", "Second thing");
  });
  await grid(page).focus();
  await page.keyboard.press("F6");
  await expect(page.getByRole("button", { name: "Dismiss notification" }).last()).toBeFocused();
  await page.keyboard.press("Enter");
  // The other notice has it now; dismissed too, the graph.
  await expect(page.getByRole("button", { name: "Dismiss notification" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => focused(page)).toBe("Commits");
});
