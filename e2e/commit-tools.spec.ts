// What changes commits already made, and changes not committed yet, end to end against the
// real core: amending the last commit from the Commit tab, a commit's message edited, a
// commit squashed into the one before it and moved (its menu's Edit commit), a file's changes
// discarded or stashed from its row's menu, and Undo on the notice of each.
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";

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
const item = (page: Page, name: string) => page.getByRole("menuitem", { name, exact: true });
const dialog = (page: Page) => page.getByRole("dialog");
const confirm = (page: Page) => page.getByRole("alertdialog");
const notice = (page: Page, text: string | RegExp) => page.getByRole("status").filter({ hasText: text });
const files = (page: Page) => page.getByRole("listbox", { name: "Changed files" });
const file = (page: Page, p: string) => files(page).locator(`[role="option"][data-path="${p}"]`);
const message = (page: Page) => page.getByTestId("commit-message");
const commitButton = (page: Page) => page.getByTestId("commit-button");
const amend = (page: Page) => page.getByTestId("commit-amend");
/** A red button takes no click just after its dialog opens (see Dialog): wait that out, from when it shows. */
const armed = async (page: Page) => {
  await expect(confirm(page)).toBeVisible();
  await page.waitForTimeout(450);
};

/** Subjects of `main`, newest first. */
const subjects = (gg: GG, repo = "tools") => gg.git(repo, "log", "--format=%s", "main").trim().split("\n");
const head = (gg: GG, repo = "tools") => gg.git(repo, "rev-parse", "HEAD").trim();
const status = (gg: GG, repo = "tools") => gg.git(repo, "status", "--porcelain").trimEnd();

/** Opens the menu of the row with `subject` and picks `name` of its Edit commit submenu. */
async function edit(page: Page, subject: string, name: string) {
  await rowOf(page, subject).locator(".subject").click({ button: "right" });
  await item(page, "Edit commit").hover();
  await item(page, name).click();
}

async function start(gg: GG, repo = "tools") {
  await gg.page.goto("/");
  await open(gg.page, gg.repoPath(repo));
  return gg.page;
}

test("amend: the last commit's message comes into the field, and the ticked files join it; Undo takes it back", async ({ gg }) => {
  const page = await start(gg);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(files(page).getByRole("option")).toHaveCount(3);
  await message(page).fill("A draft of my own");
  const before = head(gg);

  // Ticked: the last commit's message; the button says what it does; no push from here.
  await amend(page).check();
  await expect(message(page)).toHaveValue("Add the cli");
  await expect(commitButton(page)).toHaveText("Amend");
  await expect(page.getByTestId("commit-push-button")).toHaveCount(0);
  // Unticked untouched: the draft is back.
  await amend(page).uncheck();
  await expect(message(page)).toHaveValue("A draft of my own");
  await expect(commitButton(page)).toHaveText("Commit");

  // With one file and a new message.
  await amend(page).check();
  await expect(message(page)).toHaveValue("Add the cli");
  await page.getByTestId("tick-all").click();
  await file(page, "notes.md").locator(".hit").click();
  await message(page).fill("Add the cli, and notes");
  await commitButton(page).click();
  await expect(notice(page, /Amended the last commit with 1 file\./)).toBeVisible();
  expect(subjects(gg)).toEqual(["Add the cli, and notes", "Add the printer", "Add the parser", "Add the readme"]);
  expect(gg.git("tools", "show", "--format=", "--name-only", "HEAD").trim().split("\n").sort()).toEqual(["notes.md", "src/cli.ts"]);
  expect(status(gg)).toBe(" M README.md\n M src/parser.ts");
  // The form starts afresh.
  await expect(amend(page)).not.toBeChecked();
  await expect(message(page)).toHaveValue("");

  // Undo: the commit as it was, what was added to it staged again.
  await notice(page, /Amended the last commit/).getByRole("button", { name: "Undo" }).click();
  await expect(notice(page, /Undone\./)).toBeVisible();
  expect(head(gg)).toBe(before);
  expect(status(gg)).toBe(" M README.md\nA  notes.md\n M src/parser.ts");
});

test("amend with nothing ticked changes only the message", async ({ gg }) => {
  const page = await start(gg);
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByTestId("tick-all").click();
  await expect(page.getByTestId("commit-count")).toHaveText("0 of 3 files ticked");
  const tree = gg.git("tools", "rev-parse", "HEAD^{tree}").trim();
  await amend(page).check();
  await expect(message(page)).toHaveValue("Add the cli");
  // Commit with no changes is another thing: not offered beside it.
  await expect(page.getByTestId("commit-empty")).toHaveCount(0);
  await message(page).fill("Add the command line");
  await commitButton(page).click();
  await expect(notice(page, /Amended the last commit\./)).toBeVisible();
  expect(subjects(gg)[0]).toBe("Add the command line");
  expect(gg.git("tools", "rev-parse", "HEAD^{tree}").trim()).toBe(tree);
  expect(status(gg)).toBe(" M README.md\n M src/parser.ts\n?? notes.md");
});

test("a pushed commit is amended only after a red confirmation", async ({ gg }) => {
  const page = await start(gg, "commit");
  await page.keyboard.press("ControlOrMeta+k");
  const before = head(gg, "commit");
  await amend(page).check();
  await expect(message(page)).toHaveValue("Start the app");
  await message(page).fill("Start the app again");
  await commitButton(page).click();
  const c = confirm(page);
  await expect(c).toContainText("origin/main");
  await c.getByRole("button", { name: "Cancel" }).click();
  expect(head(gg, "commit")).toBe(before);
  // Still asked for: the message and the tick stay.
  await expect(message(page)).toHaveValue("Start the app again");
  await expect(amend(page)).toBeChecked();
  await commitButton(page).click();
  await armed(page);
  await confirm(page).getByRole("button", { name: "Change it anyway" }).click();
  await expect(notice(page, /Amended the last commit/)).toBeVisible();
  expect(subjects(gg, "commit")).toEqual(["Start the app again"]);
});

test("edit message: an older commit's whole message, saved; the commits after it stay; Undo", async ({ gg }) => {
  const page = await start(gg);
  const before = head(gg);
  const changes = status(gg);
  await edit(page, "Add the parser", "Edit message…");
  const d = dialog(page);
  await expect(d.getByRole("heading")).toHaveText("Edit message");
  const field = d.getByTestId("commit-message-field");
  await expect(field).toHaveValue("Add the parser\n\nIt reads one line at a time.");
  await expect(field).toBeFocused();
  // Nothing to save until it differs.
  await expect(d.getByRole("button", { name: "Save" })).toBeDisabled();
  await field.fill("Add the line parser\n\nIt reads one line at a time, and keeps its place.");
  await d.getByRole("button", { name: "Save" }).click();
  await expect(notice(page, /Changed the message/)).toBeVisible();
  expect(subjects(gg)).toEqual(["Add the cli", "Add the printer", "Add the line parser", "Add the readme"]);
  expect(gg.git("tools", "log", "-1", "--format=%b", "HEAD~2").trim()).toBe("It reads one line at a time, and keeps its place.");
  expect(status(gg)).toBe(changes);
  await expect(rowOf(page, "Add the line parser")).toBeVisible();

  await notice(page, /Changed the message/).getByRole("button", { name: "Undo" }).click();
  await expect(notice(page, /Undone\./)).toBeVisible();
  expect(head(gg)).toBe(before);
  expect(status(gg)).toBe(changes);
  await expect(rowOf(page, "Add the parser")).toBeVisible();
});

test("squash: two commits become one with both messages offered", async ({ gg }) => {
  const page = await start(gg);
  const changes = status(gg);
  await edit(page, "Add the printer", "Squash into the commit before…");
  const d = dialog(page);
  await expect(d.getByRole("heading")).toHaveText("Squash into the commit before");
  await expect(d).toContainText("Add the parser");
  await expect(d).toContainText("Add the printer");
  const field = d.getByTestId("commit-message-field");
  await expect(field).toHaveValue("Add the parser\n\nIt reads one line at a time.\n\nAdd the printer");
  await field.fill("Add the parser and the printer");
  await d.getByRole("button", { name: "Squash" }).click();
  await expect(notice(page, /Squashed 2 commits into one/)).toBeVisible();
  expect(subjects(gg)).toEqual(["Add the cli", "Add the parser and the printer", "Add the readme"]);
  expect(gg.git("tools", "show", "--format=", "--name-only", "HEAD~1").trim().split("\n").sort()).toEqual([
    "src/parser.ts",
    "src/printer.ts",
  ]);
  expect(status(gg)).toBe(changes);
});

test("move: a commit goes up or down one place; the menu says where it cannot go", async ({ gg }) => {
  const page = await start(gg);
  const changes = status(gg);
  await edit(page, "Add the parser", "Move up");
  await expect(notice(page, /Moved the commit up/)).toBeVisible();
  expect(subjects(gg)).toEqual(["Add the cli", "Add the parser", "Add the printer", "Add the readme"]);
  await expect(grid(page).locator('[data-index="2"] .subject')).toHaveText("Add the parser");
  await edit(page, "Add the parser", "Move down");
  await expect(notice(page, /Moved the commit down/)).toBeVisible();
  expect(subjects(gg)).toEqual(["Add the cli", "Add the printer", "Add the parser", "Add the readme"]);
  expect(status(gg)).toBe(changes);

  // The newest cannot go up, the first cannot go down or be squashed.
  await rowOf(page, "Add the cli").locator(".subject").click({ button: "right" });
  await item(page, "Edit commit").hover();
  await expect(item(page, "Move up")).toBeDisabled();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await rowOf(page, "Add the readme").locator(".subject").click({ button: "right" });
  await item(page, "Edit commit").hover();
  await expect(item(page, "Move down")).toBeDisabled();
  await expect(item(page, "Squash into the commit before…")).toBeDisabled();
  await expect(item(page, "Edit message…")).toBeEnabled();
});

test("discard a file's changes: asked first, in red; Undo puts them back", async ({ gg }) => {
  const page = await start(gg);
  const repo = gg.repoPath("tools");
  await page.keyboard.press("ControlOrMeta+k");
  await expect(files(page).getByRole("option")).toHaveCount(3);
  // Unticked rows act on themselves alone.
  await page.getByTestId("tick-all").click();

  await file(page, "src/parser.ts").click({ button: "right" });
  await item(page, "Discard changes…").click();
  const c = confirm(page);
  await expect(c).toContainText("src/parser.ts");
  await c.getByRole("button", { name: "Cancel" }).click();
  expect(status(gg)).toBe(" M README.md\n M src/parser.ts\n?? notes.md");

  await file(page, "src/parser.ts").click({ button: "right" });
  await item(page, "Discard changes…").click();
  await armed(page);
  await confirm(page).getByRole("button", { name: "Discard", exact: true }).click();
  await expect(notice(page, /Discarded the changes in 1 file/)).toBeVisible();
  expect(status(gg)).toBe(" M README.md\n?? notes.md");
  expect(readFileSync(path.join(repo, "src/parser.ts"), "utf8")).toBe("export const parse = 1;\n");
  await expect(files(page).getByRole("option")).toHaveCount(2);

  await notice(page, /Discarded the changes/).getByRole("button", { name: "Undo" }).click();
  await expect(notice(page, /back/i)).toBeVisible();
  expect(readFileSync(path.join(repo, "src/parser.ts"), "utf8")).toBe("export const parse = 2;\n");
  await expect(files(page).getByRole("option")).toHaveCount(3);

  // A new file is deleted by it, and said so.
  await file(page, "notes.md").click({ button: "right" });
  await item(page, "Discard changes…").click();
  await expect(confirm(page)).toContainText("is a new file");
  await armed(page);
  await confirm(page).getByRole("button", { name: "Discard", exact: true }).click();
  await expect(notice(page, /Discarded the changes in 1 file/).first()).toBeVisible();
  expect(existsSync(path.join(repo, "notes.md"))).toBe(false);
});

test("stash the ticked files: only they leave the working tree", async ({ gg }) => {
  const page = await start(gg);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(files(page).getByRole("option")).toHaveCount(3);
  // Two ticked: the menu of one of them acts on both.
  await file(page, "README.md").locator(".hit").click();
  await expect(page.getByTestId("commit-count")).toHaveText("2 of 3 files ticked");
  await file(page, "notes.md").click({ button: "right" });
  await expect(item(page, "Discard changes in the 2 ticked files…")).toBeVisible();
  await item(page, "Stash the 2 ticked files…").click();
  const d = dialog(page);
  await expect(d.getByRole("heading")).toHaveText("Stash 2 files");
  await expect(d.getByRole("checkbox")).toHaveCount(0);
  await d.getByLabel("Message (optional)").fill("Parser work");
  await d.getByRole("button", { name: "Stash", exact: true }).click();
  await expect(notice(page, /Stashed 2 files/)).toBeVisible();
  expect(status(gg)).toBe(" M README.md");
  expect(gg.git("tools", "stash", "list", "--format=%s").trim()).toBe("On main: Parser work");
  await expect(files(page).getByRole("option")).toHaveCount(1);

  // An unticked row's menu acts on it alone.
  await file(page, "README.md").click({ button: "right" });
  await expect(item(page, "Stash changes…")).toBeVisible();
  await expect(item(page, "Discard changes…")).toBeVisible();
});
