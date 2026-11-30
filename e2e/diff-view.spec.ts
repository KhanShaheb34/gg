// The diff view against the real core: a file's changes where the graph is, opened from the
// Commit tab (a click on its name; its box alone ticks it; Enter shows, Space ticks; the row
// marked as current), from a commit's files in its details (against the first parent; a root
// commit against nothing), from Committed on branch and from a row's menu; previous and next
// file, next and previous hunk; Escape back to the list, the graph as it was; every state in
// its words; a read that fails with Retry; the file changed on disk read again; committed, the
// next file in its place; copying the lines without numbers or markers; the wrap kept; a tab
// left and come back to; the least window with the side panel over the graph.
import { renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, makeRepo, openFolder, test, type Git } from "./fixtures";

test.use({ viewport: { width: 1280, height: 800 } });

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(grid(page).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });
const files = (page: Page) => page.getByTestId("commit-files");
const file = (page: Page, p: string) => files(page).locator(`[role="option"][data-path="${p}"]`);
const view = (page: Page) => page.getByTestId("diff-view");
const body = (page: Page) => page.getByTestId("diff-body");
/** The lines drawn (once they are), as git writes them: "+x", "-y", " z". */
const lines = async (page: Page) => {
  await body(page).locator(".row:not(.hunk)").first().waitFor();
  return drawn(page);
};
const drawn = (page: Page) =>
  body(page)
    .locator(".row:not(.hunk)")
    .evaluateAll((rows) =>
      rows.map((r) => {
        const mark = r.classList.contains("add") ? "+" : r.classList.contains("del") ? "-" : r.classList.contains("note") ? "\\" : " ";
        return mark + (r.querySelector(".text")?.textContent ?? "");
      }),
    );

async function commitTab(page: Page) {
  await page.keyboard.press("ControlOrMeta+k");
  await expect(file(page, "src/cart.ts")).toBeVisible();
}

test("the Commit tab: a file's name shows its changes where the graph is, its box alone ticks it; Escape goes back, the graph as it was", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  // A commit selected first: it is still selected after.
  await grid(page).locator('[data-index="2"]').click();
  await expect(grid(page).locator('[data-index="2"]')).toHaveAttribute("aria-selected", "true");
  await commitTab(page);

  await file(page, "src/cart.ts").locator(".path").click();
  await expect(view(page)).toBeVisible();
  await expect(grid(page)).toBeHidden();
  await expect(page.getByTestId("diff-path")).toContainText("cart.ts");
  await expect(page.getByTestId("diff-counts")).toHaveText("+4 −4");
  expect(await lines(page)).toContain("+\tlet total = 0;");
  expect(await lines(page)).toContain("-\tlet sum = 0;");
  // The row is the current one; still ticked (the click showed, it did not untick).
  await expect(file(page, "src/cart.ts")).toHaveAttribute("aria-current", "true");
  await expect(file(page, "src/cart.ts")).toHaveAttribute("aria-selected", "true");
  // The box alone ticks: the changes shown stay.
  await file(page, "todo.md").locator(".hit").click();
  await expect(file(page, "todo.md")).toHaveAttribute("aria-selected", "false");
  await expect(view(page)).toHaveAttribute("data-path", "src/cart.ts");
  await expect(page.getByTestId("commit-count")).toHaveText("9 of 10 files ticked");

  // Escape: closed, the focus back on the list, the graph and its selection as they were.
  await files(page).focus();
  await page.keyboard.press("Escape");
  await expect(view(page)).toBeHidden();
  await expect(files(page)).toBeFocused();
  await expect(page.getByTestId("commit-panel")).toBeVisible();
  await expect(grid(page)).toBeVisible();
  await expect(grid(page).locator('[data-index="2"]')).toHaveAttribute("aria-selected", "true");
  await expect(file(page, "src/cart.ts")).not.toHaveAttribute("aria-current", "true");

  // From the keyboard: Enter shows, the arrows follow, Space ticks without leaving the changes.
  await page.keyboard.press("Home");
  await page.keyboard.press("Enter");
  await expect(view(page)).toHaveAttribute("data-path", "big.txt");
  await page.keyboard.press("ArrowDown");
  await expect(view(page)).toHaveAttribute("data-path", "crlf.txt");
  await expect(file(page, "crlf.txt")).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Space");
  await expect(file(page, "crlf.txt")).toHaveAttribute("aria-selected", "false");
  await expect(view(page)).toHaveAttribute("data-path", "crlf.txt");
  // Escape from inside the changes: back on the list.
  await body(page).focus();
  await page.keyboard.press("Escape");
  await expect(view(page)).toBeHidden();
  await expect(files(page)).toBeFocused();
});

test("[ and ] walk the list's files, n and p the hunks; the buttons too, and the sheet lists the keys", async ({ gg }) => {
  const { page } = gg;
  const dir = makeRepo(
    "hunks",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("a.txt", "a\n");
      write("many.txt", Array.from({ length: 400 }, (_, i) => `line ${i + 1}`).join("\n") + "\n");
      write("z.txt", "z\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      write("a.txt", "a, changed\n");
      write("many.txt", Array.from({ length: 400 }, (_, i) => (i % 50 === 25 ? `line ${i + 1}, changed` : `line ${i + 1}`)).join("\n") + "\n");
      write("z.txt", "z, changed\n");
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await files(page).locator('[data-path="many.txt"] .path').click();
  await expect(body(page)).toBeVisible();
  await expect(page.getByTestId("diff-prev")).toBeEnabled();
  await page.keyboard.press("]");
  await expect(view(page)).toHaveAttribute("data-path", "z.txt");
  await expect(page.getByTestId("diff-next")).toBeDisabled();
  await page.keyboard.press("[");
  await page.keyboard.press("[");
  await expect(view(page)).toHaveAttribute("data-path", "a.txt");
  await expect(page.getByTestId("diff-prev")).toBeDisabled();
  await page.getByTestId("diff-next").click();
  await expect(view(page)).toHaveAttribute("data-path", "many.txt");

  // Eight hunks: n puts the next one at the top, p the one before.
  const topHunk = () =>
    body(page).evaluate((el) => {
      const rows = [...el.querySelectorAll<HTMLElement>("[data-hunk]")];
      const at = rows.find((r) => Math.abs(r.offsetTop - el.scrollTop) < 1);
      return at ? Number(at.dataset.hunk) : null;
    });
  await body(page).focus();
  await page.keyboard.press("n");
  await expect.poll(topHunk).toBe(1);
  await page.keyboard.press("n");
  await expect.poll(topHunk).toBe(2);
  await page.keyboard.press("p");
  await expect.poll(topHunk).toBe(1);

  await page.keyboard.press("?");
  const sheet = page.getByTestId("shortcuts");
  await expect(sheet).toContainText("Next hunk, previous hunk");
  await expect(sheet).toContainText("Previous file, next file of the list");
});

test("each state says what it is: renamed, binary, too large (Show anyway), a mode, deleted, untracked, CR LF, wrapped", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  const state = page.getByTestId("diff-state");
  const show = async (p: string) => {
    await file(page, p).locator(".path").click();
    await expect(view(page)).toHaveAttribute("data-path", p);
  };

  await show("docs/notes.md");
  await expect(page.getByTestId("diff-path")).toContainText("docs/old notes.md");
  await expect(page.getByTestId("diff-status")).toHaveText("R");
  await expect(state).toHaveText("Renamed; no line changed.");

  await show("logo.png");
  await expect(state).toContainText("A binary file");

  await show("big.txt");
  await expect(state).toContainText("Too large to show at once (575 KB)");
  await page.getByTestId("diff-anyway").click();
  await expect(body(page)).toBeVisible();
  await expect(page.getByTestId("diff-counts")).toHaveText("+100,010 −1");
  // Only the rows in view are drawn.
  expect(await body(page).locator(".row").count()).toBeLessThan(120);

  if (process.platform !== "win32") {
    await show("run.sh");
    await expect(state).toHaveText("No line changed: it became executable (mode 100644 to 100755).");
  }

  await show("gone.txt");
  await expect(page.getByTestId("diff-status")).toHaveText("D");
  expect(await lines(page)).toEqual(["-This file goes.", "-It has two lines."]);

  await show("todo.md");
  await expect(page.getByTestId("diff-status")).toHaveText("?");
  expect(await lines(page)).toEqual(["+- Add a coupon field", "+- Show the tax", "+- Round the total"]);

  // CR LF and LF mixed: the CR shown where it is.
  await show("crlf.txt");
  await expect(body(page).locator(".row.cr")).toHaveCount(3);

  // A long line scrolls sideways under the gutters, or wraps: kept in the settings.
  await show("wide.ts");
  const wide = body(page).locator(".row.add");
  expect(await body(page).evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  const oneLine = (await wide.boundingBox())!.height;
  await page.getByTestId("diff-wrap").click();
  await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
  await expect.poll(async () => (await wide.boundingBox())!.height).toBeGreaterThan(oneLine * 2);
  expect(await body(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.reload();
  await commitTab(page);
  await show("wide.ts");
  await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
});

test("a conflicted file is the working tree's lines with git's markers, said to have conflicts", async ({ gg }) => {
  const { page } = gg;
  const dir = makeRepo(
    "clash",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("a.txt", "one\ntwo\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      git("switch", "-q", "-c", "side");
      write("a.txt", "one\nSIDE\n");
      git("commit", "-q", "-am", "Side");
      git("switch", "-q", "main");
      write("a.txt", "one\nMAIN\n");
      git("commit", "-q", "-am", "Main");
      try {
        git("merge", "-q", "side");
      } catch {
        // Stopped on the conflict, as wanted.
      }
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await files(page).locator('[data-path="a.txt"] .path').click();
  await expect(page.getByTestId("diff-conflicted")).toContainText("This file has conflicts");
  expect(await lines(page)).toContain("+<<<<<<< HEAD");
  expect(await lines(page)).toContain("+>>>>>>> side");
});

test("a read that fails says why, with Retry", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  const dir = gg.repoPath("diffs");
  await open(page, dir);
  await commitTab(page);
  // Its committed copy cannot be read for a moment.
  const blob = gg.git("diffs", "rev-parse", "HEAD:src/cart.ts").trim();
  const object = path.join(dir, ".git", "objects", blob.slice(0, 2), blob.slice(2));
  renameSync(object, `${object}.away`);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(page.getByTestId("diff-error")).toContainText("Could not read the changes.");
  renameSync(`${object}.away`, object);
  await page.getByTestId("diff-retry").click();
  await expect(body(page)).toBeVisible();
  expect(await lines(page)).toContain("+\tlet total = 0;");
});

test("the changes follow the file: read again when it changes on disk; committed, the next file shows; the last one gone says so", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  const dir = gg.repoPath("diffs");
  await open(page, dir);
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(body(page)).toBeVisible();
  const cart = path.join(dir, "src", "cart.ts");
  const { readFileSync } = await import("node:fs");
  writeFileSync(cart, readFileSync(cart, "utf8") + "export const EXTRA = 1;\n");
  await expect.poll(() => lines(page), { timeout: 10_000 }).toContain("+export const EXTRA = 1;");

  // Committed in a terminal: the next file of the list takes its place.
  gg.git("diffs", "commit", "-q", "-m", "Rename the sum", "--", "src/cart.ts");
  await expect(view(page)).toHaveAttribute("data-path", "todo.md", { timeout: 10_000 });
  await expect(file(page, "todo.md")).toHaveAttribute("aria-current", "true");

  // A list of one, put back as it was: said, with Close.
  const one = makeRepo(
    "one",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("a.txt", "a\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      write("a.txt", "a, changed\n");
    },
    path.join(gg.home, "more"),
  );
  await open(page, one);
  await page.keyboard.press("ControlOrMeta+k");
  await files(page).locator('[data-path="a.txt"] .path').click();
  await expect(body(page)).toBeVisible();
  writeFileSync(path.join(one, "a.txt"), "a\n");
  await expect(page.getByTestId("diff-gone")).toHaveText("No changes now: it was committed, or put back as it was.", { timeout: 10_000 });
  await page.getByTestId("diff-gone-close").click();
  await expect(view(page)).toBeHidden();
  await expect(page.locator("body")).not.toBeFocused();
});

test("a commit's file in its details: against its first parent (a merge says so), a root commit against nothing", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  const details = page.getByTestId("commit-details");
  const row = (subject: string) => grid(page).locator('[role="row"]', { hasText: subject }).first();
  // The rows stop moving first: the worktree's changes come in as a row of their own at the
  // top once its status is read, and every row moves down by one. A click aimed before that
  // lands on the commit below the one meant.
  await expect(grid(page).locator('[data-index="0"] .subject')).toHaveText(/^Uncommitted changes/);
  const select = async (subject: string) => {
    await row(subject).click();
    await expect(row(subject)).toHaveAttribute("aria-selected", "true");
  };

  await select("Price the cart");
  await details.locator('[data-file="src/cart.ts"]').click();
  await expect(view(page)).toHaveAttribute("data-path", "src/cart.ts");
  expect(await lines(page)).toEqual(expect.arrayContaining(['+import { tax } from "./tax";', '+import { round } from "./round";']));
  await expect(page.getByTestId("diff-against")).toHaveCount(0);
  await expect(details.locator('[data-file="src/cart.ts"]')).toHaveAttribute("aria-current", "true");
  // ] goes to the commit's next file, in the order shown.
  await page.keyboard.press("]");
  await expect(view(page)).toHaveAttribute("data-path", "README.md");
  // Escape: back to the details' list, the graph as it was.
  await page.keyboard.press("Escape");
  await expect(view(page)).toBeHidden();
  await expect(details.getByRole("tree", { name: "Changed files" })).toBeFocused();

  await select("Merge branch");
  await details.locator('[data-file="src/coupon.ts"]').click();
  await expect(page.getByTestId("diff-against")).toHaveText("against first parent");
  expect(await lines(page)).toEqual(['+export const COUPON = "SAVE10";']);
  await page.keyboard.press("Escape");

  await select("Start the shop");
  await details.locator('[data-file="README.md"]').click();
  expect(await lines(page)).toEqual(["+# Shop"]);
});

test("Committed on branch: a file's changes over the branch's commits, from the mouse and the keys", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("branchfiles"));
  await page.keyboard.press("ControlOrMeta+k");
  const list = page.getByTestId("branch-files-list");
  await expect(list).toBeVisible();
  await list.locator('[data-path="src/report.ts"]').click();
  await expect(view(page)).toHaveAttribute("data-path", "src/report.ts");
  await expect(page.getByTestId("diff-counts")).toHaveText("+2 −1");
  await expect(list.locator('[data-path="src/report.ts"]')).toHaveAttribute("aria-current", "true");
  await list.focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("Enter");
  const first = await list.locator('[role="option"]').first().getAttribute("data-path");
  await expect(view(page)).toHaveAttribute("data-path", first!);
  await page.keyboard.press("Escape");
  await expect(view(page)).toBeHidden();
  await expect(list).toBeFocused();
});

test("a row's menu shows its changes first", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "todo.md").click({ button: "right" });
  const items = page.getByRole("menuitem");
  await expect(items.first()).toHaveText("Show changes");
  await items.first().click();
  await expect(view(page)).toHaveAttribute("data-path", "todo.md");
});

test("a copy takes the lines' own text, without numbers or markers; ⌘A takes every line", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(body(page)).toBeVisible();
  // What a copy hands the clipboard, as the page's own listener after the view's sees it.
  const copied = () =>
    page.evaluate(() => {
      let got = "";
      const take = (e: ClipboardEvent) => (got = e.clipboardData?.getData("text/plain") ?? "");
      document.addEventListener("copy", take);
      document.execCommand("copy");
      document.removeEventListener("copy", take);
      return got;
    });
  // From the middle of a removed line to the middle of the line that replaced it.
  await body(page).evaluate((el) => {
    const texts = [...el.querySelectorAll<HTMLElement>(".row.del .text, .row.add .text")];
    const textNodes = (cell: HTMLElement) => {
      const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
      const out: Text[] = [];
      while (walk.nextNode()) if ((walk.currentNode as Text).length > 0) out.push(walk.currentNode as Text);
      return out;
    };
    const range = document.createRange();
    range.setStart(textNodes(texts[0])[0], 1);
    const last = textNodes(texts[1]);
    const end = last[last.length - 1];
    range.setEnd(end, end.length);
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    sel.addRange(range);
  });
  expect(await copied()).toBe("let sum = 0;\n\tlet total = 0;");
  await body(page).focus();
  await page.keyboard.press("ControlOrMeta+a");
  const all = await copied();
  expect(all.slice(0, 67)).toBe("export type Item = { name: string; cents: number; count: number };\n");
  expect(all).toContain("\tlet sum = 0;\n\tlet total = 0;");
  expect(all).not.toMatch(/^[+-]/m);
  expect(all).not.toContain("@@");
});

test("a tab left and come back to shows the same changes; the least window, the side panel over them", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(body(page)).toBeVisible();
  await open(page, gg.repoPath("small"));
  await expect(view(page)).toBeHidden();
  await expect(grid(page)).toBeVisible();
  await page.getByRole("tab", { name: "diffs", exact: true }).click();
  await expect(view(page)).toHaveAttribute("data-path", "src/cart.ts");
  await expect(body(page)).toBeVisible();

  await page.setViewportSize({ width: 800, height: 500 });
  // The header's tools all in view, the path cut rather than them.
  for (const id of ["diff-prev", "diff-next", "diff-copy", "diff-editor", "diff-wrap", "diff-close"]) {
    const box = (await page.getByTestId(id).boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(800);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(800);
  // F6 reaches the changes, as it does the graph.
  await page.keyboard.press("F6");
  await expect(body(page)).toBeFocused();
});

test("after the list is read again the keys stay on the file shown, and a row's menu shows the file it was opened on", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "run.sh").locator(".path").click();
  await expect(view(page)).toHaveAttribute("data-path", "run.sh");
  // A file above it put back: the list is read again, every row below it one up.
  gg.git("diffs", "checkout", "--", "crlf.txt");
  await expect(file(page, "crlf.txt")).toHaveCount(0, { timeout: 10_000 });
  await files(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(view(page)).toHaveAttribute("data-path", "src/cart.ts");
  await expect(file(page, "src/cart.ts")).toHaveAttribute("aria-current", "true");

  // The menu open on todo.md while the list is read again: it still shows todo.md.
  await file(page, "todo.md").click({ button: "right" });
  await expect(page.getByRole("menuitem").first()).toHaveText("Show changes");
  gg.git("diffs", "checkout", "--", "big.txt");
  await expect(file(page, "big.txt")).toHaveCount(0, { timeout: 10_000 });
  await page.getByRole("menuitem").first().click();
  await expect(view(page)).toHaveAttribute("data-path", "todo.md");
});

test("⌘A is of the file it was pressed in: the next file shown, a copy takes nothing", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(body(page)).toBeVisible();
  const copied = () =>
    page.evaluate(() => {
      let got = "";
      const take = (e: ClipboardEvent) => (got = e.clipboardData?.getData("text/plain") ?? "");
      document.addEventListener("copy", take);
      document.execCommand("copy");
      document.removeEventListener("copy", take);
      return got;
    });
  await body(page).focus();
  await page.keyboard.press("ControlOrMeta+a");
  expect(await copied()).toContain("let total = 0;");
  await page.getByTestId("diff-next").click();
  await expect(view(page)).toHaveAttribute("data-path", "todo.md");
  await expect(body(page)).toBeVisible();
  await body(page).focus();
  expect(await copied()).toBe("");
  await expect(body(page)).not.toHaveClass(/\ball\b/);
});

test("read again, the view stays on the line at its top, a removed line too", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  const dir = gg.repoPath("diffs");
  await open(page, dir);
  await commitTab(page);
  await file(page, "long.txt").locator(".path").click();
  await expect(body(page)).toBeVisible();
  // Every line of long.txt changed: its 3,000 removed lines come first. The view on line 1,500 of them.
  const atTop = () =>
    body(page).evaluate((el) => {
      const rows = [...el.querySelectorAll<HTMLElement>(".row[data-row]")];
      const top = el.scrollTop;
      const first = rows
        .filter((r) => parseFloat(r.style.top) + r.offsetHeight > top)
        .sort((a, b) => parseFloat(a.style.top) - parseFloat(b.style.top))[0];
      return { kind: first?.className ?? "", old: first?.querySelector(".num")?.textContent ?? "" };
    });
  await body(page).evaluate((el) => {
    const row = el.querySelector<HTMLElement>(".row[data-row]")!;
    el.scrollTop = row.offsetHeight * 1500;
    el.dispatchEvent(new Event("scroll"));
  });
  await expect.poll(atTop).toMatchObject({ old: "1500" });
  expect((await atTop()).kind).toContain("del");
  // A line added at its end: read again, the top as it was.
  const { appendFileSync } = await import("node:fs");
  appendFileSync(path.join(dir, "long.txt"), "one more line\n");
  await expect(page.getByTestId("diff-counts")).toHaveText("+3,001 −3,000", { timeout: 10_000 });
  await expect.poll(atTop).toMatchObject({ old: "1500" });
});

test("read again and failing, the lines shown stay, said to be as they were, with Retry", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  const dir = gg.repoPath("diffs");
  await open(page, dir);
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  expect(await lines(page)).toContain("+\tlet total = 0;");
  const blob = gg.git("diffs", "rev-parse", "HEAD:src/cart.ts").trim();
  const object = path.join(dir, ".git", "objects", blob.slice(0, 2), blob.slice(2));
  renameSync(object, `${object}.away`);
  const cart = path.join(dir, "src", "cart.ts");
  const { readFileSync } = await import("node:fs");
  writeFileSync(cart, readFileSync(cart, "utf8") + "export const EXTRA = 1;\n");
  await expect(page.getByTestId("diff-reread-error")).toContainText("Could not read it again", { timeout: 10_000 });
  await expect(page.getByTestId("diff-reread-error")).toContainText("These lines are as they were.");
  expect(await lines(page)).toContain("+\tlet total = 0;");
  renameSync(`${object}.away`, object);
  await page.getByTestId("diff-reread-retry").click();
  await expect(page.getByTestId("diff-reread-error")).toBeHidden();
  expect(await lines(page)).toContain("+export const EXTRA = 1;");
});

test("the side panel hidden from inside it while changes show: the focus goes to the changes", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "src/cart.ts").locator(".path").click();
  await expect(body(page)).toBeVisible();
  await files(page).focus();
  await page.keyboard.press("ControlOrMeta+b");
  await expect(page.locator('[data-region="side-panel"]')).toBeHidden();
  await expect(body(page)).toBeFocused();
});

test("the last untracked file committed: no changes now, never its lines again as added", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  let git: Git | null = null;
  const one = makeRepo(
    "lone",
    (g, write) => {
      git = g;
      g("init", "-q", "-b", "main");
      write("a.txt", "a\n");
      g("add", "-A");
      g("commit", "-q", "-m", "Start");
      write("new.txt", "new\nfile\n");
    },
    path.join(gg.home, "more"),
  );
  await open(page, one);
  await page.keyboard.press("ControlOrMeta+k");
  await files(page).locator('[data-path="new.txt"] .path').click();
  expect(await lines(page)).toEqual(["+new", "+file"]);
  // In a terminal, as the fixture's own git (no user configuration).
  git!("add", "new.txt");
  git!("commit", "-q", "-m", "Add it");
  await expect(page.getByTestId("diff-gone")).toHaveText("No changes now: it was committed, or put back as it was.", { timeout: 10_000 });
  await expect(body(page)).toHaveCount(0);
});


test("a stash's file in its details: against the commit it was made on", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("stashes"));
  const row = grid(page).locator('[role="row"]', { hasText: "Keep the parser draft" }).first();
  await row.click();
  await expect(row).toHaveAttribute("aria-selected", "true");
  const details = page.getByTestId("commit-details");
  await details.locator('[data-file="log.txt"]').click();
  await expect(view(page)).toHaveAttribute("data-path", "log.txt");
  // A stash is a merge (its index, its untracked files): against its first parent, said so.
  await expect(page.getByTestId("diff-against")).toHaveText("against first parent");
  expect(await lines(page)).toContain("+draft");
  await page.keyboard.press("Escape");
  await expect(view(page)).toBeHidden();
});

test("the keys follow the file the view shows, however it came to show it; F6 from the view's own buttons goes on to the side panel", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("diffs"));
  await commitTab(page);
  await file(page, "big.txt").locator(".path").click();
  await page.getByTestId("diff-next").click();
  await expect(view(page)).toHaveAttribute("data-path", "crlf.txt");
  await files(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(view(page)).toHaveAttribute("data-path", "docs/notes.md");

  // F6 from Wrap: the view is the main region, its header too.
  await page.getByTestId("diff-wrap").focus();
  await page.keyboard.press("F6");
  await expect(page.getByTestId("commit-message")).toBeFocused();
  await page.keyboard.press("Escape");

  // Committed on branch: the same.
  await open(page, gg.repoPath("branchfiles"));
  await page.keyboard.press("ControlOrMeta+k");
  const list = page.getByTestId("branch-files-list");
  await expect(list).toBeVisible();
  const paths = await list.locator('[role="option"]').evaluateAll((rows) => rows.map((r) => r.getAttribute("data-path")!));
  expect(paths.length).toBeGreaterThanOrEqual(3);
  await list.locator(`[data-path="${paths[0]}"]`).click();
  await page.getByTestId("diff-next").click();
  await expect(view(page)).toHaveAttribute("data-path", paths[1]);
  await list.focus();
  await page.keyboard.press("ArrowDown");
  await expect(view(page)).toHaveAttribute("data-path", paths[2]);
});
