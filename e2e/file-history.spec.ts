// A file's History and blame (a file row's menu, in the Commit tab, a commit's files and
// Committed on branch), end to end against the real core: the commits that changed it, through
// a rename; each line's commit, lines not committed yet said so; a click goes to the commit in
// the graph, from History with the file's changes in it shown.
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, openFolder, test } from "./fixtures";

test.use({ viewport: { width: 1280, height: 800 } });

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(grid(page).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });
const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const rowOf = (page: Page, subject: string) =>
  grid(page).locator('[role="row"]', { has: page.locator(".subject", { hasText: new RegExp(`^${esc(subject)}$`) }) });
const sheet = (page: Page) => page.getByTestId("file-history");
const commits = (page: Page) => sheet(page).getByTestId("file-history-commit");
const tab = (page: Page, name: "History" | "Blame") => sheet(page).getByRole("radio", { name, exact: true });
const changed = (page: Page, p: string) => page.getByRole("listbox", { name: "Changed files" }).locator(`[role="option"][data-path="${p}"]`);
const diff = (page: Page) => page.getByTestId("diff-view");

/** Opens History and blame from `row`'s menu. */
async function historyOf(page: Page, row: ReturnType<Page["locator"]>) {
  await row.click({ button: "right" });
  await page.getByRole("menuitem", { name: "History and blame…", exact: true }).click();
  await expect(sheet(page)).toBeVisible();
}

test("a changed file's history lists its commits; a click goes to the commit and shows the file's changes in it", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("tools"));
  await page.keyboard.press("ControlOrMeta+k");

  await historyOf(page, changed(page, "src/parser.ts"));
  await expect(sheet(page).getByRole("heading")).toHaveText("parser.ts");
  await expect(sheet(page).getByTestId("file-history-path")).toHaveText("src/parser.ts");
  await expect(tab(page, "History")).toHaveAttribute("aria-checked", "true");
  await expect(commits(page)).toHaveCount(1);
  await expect(commits(page).first()).toContainText("Add the parser");
  await expect(commits(page).first()).toContainText("Ada Lovelace");
  // The keys are on the list: Enter goes to the commit.
  await expect(sheet(page).getByTestId("file-history-list")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(sheet(page)).toHaveCount(0);
  // Its changes show where the graph is; behind them the commit is the selected one.
  await expect(diff(page)).toHaveAttribute("data-path", "src/parser.ts");
  await expect(diff(page)).toContainText("export const parse = 1;");
  await page.getByTestId("diff-close").click();
  await expect(rowOf(page, "Add the parser")).toHaveAttribute("aria-selected", "true");

  // A file no commit has yet.
  await historyOf(page, changed(page, "notes.md"));
  await expect(sheet(page).getByTestId("file-history-none")).toHaveText("No commit has changed this file yet.");
  await tab(page, "Blame").click();
  await expect(sheet(page).getByTestId("file-blame-state")).toHaveText("This file is not committed yet: there is nothing to blame.");
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toHaveCount(0);
});

test("blame says each line's commit, and which lines are not committed yet; a click goes to the commit", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("tools"));
  await page.keyboard.press("ControlOrMeta+k");

  await historyOf(page, changed(page, "README.md"));
  await tab(page, "Blame").click();
  const blame = sheet(page).getByTestId("file-blame");
  const line = (n: number) => blame.locator(`[data-line="${n}"]`);
  await expect(blame.locator("[data-line]")).toHaveCount(3);
  // The first line is the first commit's; the two after it are new.
  await expect(line(1)).toContainText("# Tools");
  await expect(line(1).getByTestId("file-blame-commit")).toContainText("Ada Lovelace");
  await expect(line(2)).toContainText("Not committed yet");
  await expect(line(3)).toContainText("A parser and a printer.");
  // Said once for the run of lines.
  await expect(blame.getByText("Not committed yet")).toHaveCount(1);
  // Back on History, what was read is still there.
  await tab(page, "History").click();
  await expect(commits(page)).toHaveCount(1);
  await tab(page, "Blame").click();

  await line(1).getByTestId("file-blame-commit").click();
  await expect(sheet(page)).toHaveCount(0);
  await expect(rowOf(page, "Add the readme")).toHaveAttribute("aria-selected", "true");
});

test("history follows a rename, from Committed on branch; a commit's file has it too, a binary file with no blame", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("branchfiles"));
  await page.keyboard.press("ControlOrMeta+k");

  await historyOf(page, page.locator('[data-testid="branch-file"][data-path="docs/guide.md"]'));
  await expect(commits(page)).toHaveCount(2);
  await expect(commits(page).nth(0)).toContainText("Rework the report");
  await expect(commits(page).nth(0)).toContainText("renamed from docs/old-guide.md");
  await expect(commits(page).nth(1)).toContainText("Start the report");
  // The older commit, by the keys: the file under the name it had there.
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(sheet(page)).toHaveCount(0);
  await expect(diff(page)).toHaveAttribute("data-path", "docs/old-guide.md");
  await page.getByTestId("diff-close").click();
  await expect(rowOf(page, "Start the report")).toHaveAttribute("aria-selected", "true");

  // A commit's files, in its details.
  await rowOf(page, "Add a logo and a module").locator(".subject").click();
  const details = page.getByTestId("commit-details");
  await historyOf(page, details.locator('[data-file="assets/logo.bin"]'));
  await expect(commits(page)).toHaveCount(1);
  await tab(page, "Blame").click();
  await expect(sheet(page).getByTestId("file-blame-state")).toHaveText("A binary file has no lines to blame.");
  await sheet(page).getByRole("button", { name: "Close" }).click();
  await expect(sheet(page)).toHaveCount(0);
});

test("a rename staged, not committed yet: its History is the old name's; its Blame the new file's", async ({ gg }) => {
  const { page } = gg;
  gg.git("tools", "mv", "src/parser.ts", "src/reader.ts");
  await page.goto("/");
  await open(page, gg.repoPath("tools"));
  await page.keyboard.press("ControlOrMeta+k");

  await historyOf(page, changed(page, "src/reader.ts"));
  await expect(sheet(page).getByTestId("file-history-path")).toHaveText("src/reader.ts");
  await expect(commits(page)).toHaveCount(1);
  await expect(commits(page).first()).toContainText("Add the parser");
  await tab(page, "Blame").click();
  await expect(sheet(page).getByTestId("file-blame")).toContainText("export const parse = 2;");
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toHaveCount(0);
});
