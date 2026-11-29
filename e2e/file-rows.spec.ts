// Small things about files, names and code: a file row's menu (Copy path; Open in editor and
// Reveal where the file is in the active worktree) in the commit panel, a commit's details,
// Committed on branch and a pull request's files; "binary" in Committed on branch as in the
// details; a branch picker's long names cut in the middle with their tooltips; a comment's code
// block a Tab stop only when it is wider than its room.
import { writeFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, makeRepo, openFolder, test } from "./fixtures";
import { replyFiles } from "./inboxData";
import { answer, comment, view } from "./prDetailsData";

test.use({ viewport: { width: 1280, height: 800 } });

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

const menuItem = (page: Page, name: string) => page.getByRole("menuitem", { name, exact: true });
const reveal = process.platform === "darwin" ? "Reveal in Finder" : process.platform === "win32" ? "Show in Explorer" : "Open containing folder";

test("a file row's menu in the commit panel: Copy path, Open in editor, Reveal; a deleted file only copies", async ({ gg, context }) => {
  const { page } = gg;
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");
  const repo = gg.repoPath("commit");
  await open(page, repo);
  await page.keyboard.press("ControlOrMeta+k");
  const files = page.getByRole("listbox", { name: "Changed files" });
  const row = files.locator('[role="option"][data-path="src/app.ts"]');
  await row.click({ button: "right" });
  await menuItem(page, "Copy path").click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("src/app.ts");
  await expect(page.getByTestId("copied")).toHaveText("Copied");

  await row.click({ button: "right" });
  await menuItem(page, "Open in editor").click();
  // Without an editor set, macOS opens the file as text; elsewhere the worktree's folder opens
  // (and a note says so): either way, one launch, for this file or its worktree.
  const opened = process.platform === "darwin" ? path.join("src", "app.ts") : path.basename(repo);
  await expect.poll(() => gg.launches().some((l) => l.some((a) => a.endsWith(opened)))).toBe(true);
  const before = gg.launches().length;
  await row.click({ button: "right" });
  await page.getByRole("menuitem").filter({ hasText: /Reveal|Show in|containing/ }).click();
  await expect.poll(() => gg.launches().length).toBe(before + 1);

  // Deleted: only its path to copy.
  await files.locator('[role="option"][data-path="old.txt"]').click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Open in editor" })).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");

  // From the keyboard: Shift+F10 on the row the keys are on.
  await files.focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+F10");
  await expect(menuItem(page, "Copy path")).toBeVisible();
  await page.keyboard.press("Escape");
  void reveal;
});

test("Committed on branch says binary as the details do, its text selectable, its rows with a menu; a commit's files too", async ({ gg, context }) => {
  const { page } = gg;
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");
  await open(page, gg.repoPath("branchfiles"));
  await page.keyboard.press("ControlOrMeta+k");
  const logo = page.locator('[data-testid="branch-file"][data-path="assets/logo.bin"]');
  await expect(logo.locator(".counts")).toHaveText("binary");
  await expect(logo.locator(".name")).toHaveCSS("user-select", "text");
  await logo.click({ button: "right" });
  await menuItem(page, "Copy path").click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("assets/logo.bin");
  // A file deleted on the branch: nothing to open.
  await page.locator('[data-testid="branch-file"][data-path="legacy.txt"]').click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Open in editor" })).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");

  // A commit's details: its files have the same menu.
  await page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"]').click();
  const details = page.getByTestId("commit-details");
  const first = details.locator("[data-file]").first();
  await first.click({ button: "right" });
  await expect(menuItem(page, "Copy path")).toBeVisible();
  await expect(menuItem(page, "Open in editor")).toBeVisible();
  await page.keyboard.press("Escape");
});

test("a pull request's files on its page: Copy path only (its repository is not open here)", async ({ gg, context }) => {
  const { page } = gg;
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const { replyInbox, MIX } = await import("./inboxData");
  replyInbox(gg, MIX);
  answer(gg, 42, view(42, { comments: [comment("1", "ada", "Thanks.", 5)], reviews: [] }));
  replyFiles(gg, 42, [[{ filename: "src/index.ts", status: "modified", additions: 2, deletions: 1, changes: 3, patch: "@@" }]]);
  await page.goto("/");
  await page.getByTestId("inbox-button").click();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  const row = page.locator('[data-testid="pr-file"][data-path="src/index.ts"]');
  await row.click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Open in editor" })).toHaveAttribute("aria-disabled", "true");
  await menuItem(page, "Copy path").click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("src/index.ts");
});

test("the branch picker cuts a long name in the middle, its end kept, the whole name in its tooltip", async ({ gg }) => {
  const { page } = gg;
  const long = "feature/payments-service-rework-the-checkout-summary-and-the-receipts-v2";
  const dir = makeRepo(
    "names",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("a.txt", "a\n");
      git("add", "-A");
      git("commit", "-q", "-m", "First");
      git("branch", long);
      git("branch", long.replace("-v2", "-v3"));
    },
    path.join(gg.home, "more"),
  );
  await page.setViewportSize({ width: 900, height: 700 });
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+p");
  const row = page.locator(`[role="option"][data-name="${long}"]`);
  const name = row.locator(".name");
  await expect(name).toHaveAttribute("title", long);
  await expect(name.locator(".name-tail")).toHaveText("-receipts-v2");
  // The end shows whole; the start gives way.
  expect(await name.locator(".name-tail").evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await expect(page.locator(`[role="option"][data-name="${long.replace("-v2", "-v3")}"] .name-tail`)).toHaveText("-receipts-v3");
});

test("a comment's code block is a Tab stop only when it is wider than its room", async ({ gg }: { gg: GG }) => {
  const { page } = gg;
  const { replyInbox, MIX } = await import("./inboxData");
  replyInbox(gg, MIX);
  const wide = "const x = " + "'a very long string that goes on and on'".repeat(8) + ";";
  answer(gg, 42, view(42, { comments: [comment("1", "ada", "```\nshort()\n```\n\n```\n" + wide + "\n```", 5)], reviews: [] }));
  await page.goto("/");
  await page.getByTestId("inbox-button").click();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  const blocks = page.getByTestId("md-code");
  await expect(blocks).toHaveCount(2);
  await expect(blocks.nth(0)).not.toHaveAttribute("tabindex");
  await expect(blocks.nth(1)).toHaveAttribute("tabindex", "0");
  await expect(blocks.nth(1)).toHaveAccessibleName("Code, scrolls sideways");
  await blocks.nth(1).focus();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => blocks.nth(1).evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  void writeFileSync;
});

test("a pull request's file on its page shows its changes over the page; Escape goes back to the page as it was", async ({ gg }) => {
  const { page } = gg;
  const { replyInbox, MIX } = await import("./inboxData");
  replyInbox(gg, MIX);
  answer(gg, 42, view(42, { comments: [comment("1", "ada", "Thanks.", 5)], reviews: [] }));
  replyFiles(gg, 42, [[{ filename: "src/index.ts", status: "modified", additions: 1, deletions: 1, changes: 2, patch: "@@ -3 +3 @@\n-old line\n+new line" }]]);
  await page.goto("/");
  await page.getByTestId("inbox-button").click();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  const row = page.locator('[data-testid="pr-file"][data-path="src/index.ts"]');
  await row.click();
  await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", "src/index.ts");
  await expect(page.getByTestId("inbox-pr-scroll")).toBeHidden();
  await expect(page.getByTestId("diff-body").locator(".row.del .text")).toHaveText("old line");
  await expect(page.getByTestId("diff-body").locator(".row.add .num").nth(1)).toHaveText("3");
  // A pull request's file cannot be opened in the editor from here.
  await expect(page.getByTestId("diff-editor")).toBeDisabled();
  await page.getByTestId("diff-body").focus();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("diff-view")).toBeHidden();
  // Still on the pull request's page (Escape closed the changes only), the focus on its files.
  await expect(page.getByTestId("inbox-pr-page")).toBeVisible();
  await expect(page.getByTestId("pr-files-list")).toBeFocused();
});
