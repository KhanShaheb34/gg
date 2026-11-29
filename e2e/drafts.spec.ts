// What the user was writing survives a quit: a commit message per worktree, a reply per pull
// request thread, a pull request's title and description per branch, kept in gg's config folder (never in the repository), restored only for the
// same target, gone once committed, sent or discarded.
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";
import { MIX, replyInbox } from "./inboxData";
import { answer, comment, threads, view } from "./prDetailsData";

test.use({ viewport: { width: 1280, height: 800 }, ggDevserverArgs: ["--pr-details-every-ms", "0"] });

const message = (page: Page) => page.getByTestId("commit-message");
const draftsFile = (gg: GG) => path.join(gg.home, "config", "drafts.json");
const keptText = (gg: GG) => (existsSync(draftsFile(gg)) ? readFileSync(draftsFile(gg), "utf8") : "");

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
}

test("a commit message half written comes back after a quit, for its worktree only; Discard and a commit take it away", async ({ gg }) => {
  const { page } = gg;
  const repo = gg.repoPath("commit");
  await page.goto("/");
  await open(page, repo);
  await page.keyboard.press("ControlOrMeta+k");
  await message(page).fill("Half a message about the parser");
  await expect.poll(() => keptText(gg)).toContain("Half a message about the parser");
  // Kept in gg's folder, not in the repository.
  expect(gg.git("commit", "status", "--porcelain")).not.toContain("drafts");

  await gg.relaunch();
  await expect(page.getByRole("tab", { name: "commit", exact: true })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  await expect(message(page)).toHaveValue("Half a message about the parser");
  await expect(page.getByTestId("commit-kept")).toContainText("Kept from before gg was closed");
  // Another worktree's panel: not its message.
  await page.getByTestId("side-tab-worktrees").click();
  await page.getByRole("grid", { name: "Worktrees" }).locator('[role="row"][data-path$="topic"]').click({ button: "right" });
  await page.getByRole("menuitem", { name: "Commit…" }).click();
  await expect(message(page)).toHaveValue("");
  await page.getByTestId("commit-worktree-return").click();
  await expect(message(page)).toHaveValue("Half a message about the parser");

  // Discard: gone, here and in the file.
  await page.getByTestId("commit-kept-discard").click();
  await expect(message(page)).toHaveValue("");
  await expect.poll(() => keptText(gg)).not.toContain("Half a message");

  // Committed: gone too.
  await message(page).fill("Everything at once");
  await expect.poll(() => keptText(gg)).toContain("Everything at once");
  await page.getByTestId("commit-button").click();
  await expect(page.getByTestId("commit-clean")).toBeVisible();
  await expect.poll(() => keptText(gg)).not.toContain("Everything at once");
});

test("a reply half written on a pull request's page comes back after a quit; discarded, it goes", async ({ gg }) => {
  const { page } = gg;
  replyInbox(gg, MIX);
  const parser = { id: "PRRT_parser", path: "src/parser.ts", line: 42, comments: [{ id: "c1", login: "ada", body: "This loses the position.", minutesAgo: 80 }] };
  answer(gg, 42, view(42, { comments: [comment("1", "ada", "Thanks.", 90)], reviews: [] }), threads([parser]));
  await page.goto("/");
  await page.getByTestId("inbox-button").click();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  const thread = page.locator('[data-testid="pr-comment"][data-kind="thread"]', { hasText: "parser.ts" });
  await thread.getByTestId("pr-reply-box-field").fill("Which position do you mean?");
  await expect.poll(() => keptText(gg)).toContain("Which position do you mean?");

  await gg.relaunch();
  await page.getByTestId("inbox-button").click();
  await page.locator('[data-testid="inbox-pr"][data-key="github.com/hub/dog#42"]').click();
  const field = page.locator('[data-testid="pr-comment"][data-kind="thread"]', { hasText: "parser.ts" }).getByTestId("pr-reply-box-field");
  await expect(field).toHaveValue("Which position do you mean?");
  // Discard: gone.
  await page.getByTestId("pr-reply-box-discard").click();
  await expect(field).toHaveValue("");
  await expect.poll(() => keptText(gg)).not.toContain("Which position");
});

test("a pull request's title and description written for a branch come back after a quit, with Discard back to the suggestion", async ({ gg }) => {
  const { page } = gg;
  gg.gh.reply("pr-list", 0, "[]");
  gg.gh.reply("pr-list-head", 0, "[]");
  gg.gh.reply("repo-view", 0, JSON.stringify({ defaultBranchRef: { name: "main" } }));
  await page.goto("/");
  await open(page, gg.repoPath("prs"));
  const openForm = async () => {
    await page.getByRole("grid", { name: "Commits" }).locator('[data-ref="fix/typo"]').first().locator(".name").click({ button: "right" });
    await page.getByRole("menuitem", { name: "Create pull request…" }).click();
    await expect(page.getByTestId("pr-title")).toBeVisible();
  };
  await openForm();
  // The suggestion in first (the branch's subject), then the user's own title.
  const suggested = "Typo";
  await expect(page.getByTestId("pr-title")).toHaveValue(suggested);
  await page.getByTestId("pr-title").fill("Fix the typo in the parser's error");
  await expect.poll(() => keptText(gg)).toContain("Fix the typo in the parser's error");

  await gg.relaunch();
  await expect(page.getByRole("tab", { name: "prs", exact: true })).toBeVisible();
  await openForm();
  await expect(page.getByTestId("pr-title")).toHaveValue("Fix the typo in the parser's error");
  await expect(page.getByTestId("pr-kept")).toContainText("Kept from before gg was closed");
  await page.getByTestId("pr-kept-discard").click();
  await expect(page.getByTestId("pr-title")).toHaveValue(suggested);
  await expect.poll(() => keptText(gg)).not.toContain("parser's error");
});
