// The Commit tab in tight and awkward places: the least window with everything open at once
// (an enlarged message, an AI tool's failure, Committed on branch) and a notice showing, a file
// list that cannot be read (Retry, said once, the last list kept), conflicts left by a stash (no
// empty commit offered), git's merge message that does not outlive its merge, and Stash
// changes… from the tab's own menu.
import { writeFileSync } from "node:fs";
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

const files = (page: Page) => page.getByRole("listbox", { name: "Changed files" });
const message = (page: Page) => page.getByTestId("commit-message");
const commitButton = (page: Page) => page.getByTestId("commit-button");
const pushButton = (page: Page) => page.getByTestId("commit-push-button");
const reason = (page: Page) => page.getByTestId("commit-reason");

/** Whether `el` lies wholly inside the window and nothing is drawn over its middle. */
async function reachable(page: Page, el: Locator): Promise<boolean> {
  const box = await el.boundingBox();
  const vp = page.viewportSize()!;
  if (!box || box.y < 0 || box.x < 0 || box.y + box.height > vp.height || box.x + box.width > vp.width) return false;
  return el.evaluate((node, [x, y]) => {
    const top = document.elementFromPoint(x, y);
    return top !== null && (top === node || node.contains(top));
  }, [box.x + box.width / 2, box.y + box.height / 2]);
}

const overlaps = (a: { x: number; y: number; width: number; height: number }, b: typeof a) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

test("at the least window, with the message enlarged, an AI failure and Committed on branch open, both buttons stay in the window; a notice keeps clear", async ({ gg }) => {
  const { page } = gg;
  gg.ai.install("claude");
  const repo = gg.repoPath("branchfiles");
  writeFileSync(path.join(repo, "src", "report.ts"), "export const a = 10;\n");
  await page.setViewportSize({ width: 800, height: 500 });
  await page.goto("/");
  await open(page, repo);
  await page.evaluate(async () => {
    const { api } = await import("/src/lib/ipc.ts");
    const { app } = await import("/src/lib/state/app.svelte.ts");
    app.settings = await api.updateSettings({ aiNoticeSeen: ["claude", "codex"] });
  });
  await page.keyboard.press("ControlOrMeta+k");
  await expect(files(page).getByRole("option")).toHaveCount(1);
  await message(page).fill("Tidy the report\n\nA longer body that goes on.");
  // The message dragged to its tallest.
  await message(page).evaluate((el) => (el.style.height = "220px"));
  gg.ai.reply("claude", 1, "Not logged in · Please run /login\n");
  await page.getByTestId("commit-ai").click();
  await expect(page.getByTestId("commit-ai-problem")).toBeVisible();
  await page.getByTestId("branch-files-toggle").click();
  await expect(page.getByTestId("branch-files")).toHaveClass(/open/);

  await expect.poll(() => reachable(page, commitButton(page))).toBe(true);
  await expect.poll(() => reachable(page, pushButton(page))).toBe(true);

  // A notice comes: it keeps clear of the panel over the graph, its buttons and the focus.
  await message(page).focus();
  await page.evaluate(async () => {
    const { toast } = await import("/src/lib/state/app.svelte.ts");
    toast("error", "Could not reach origin: the network is down for a while longer than usual");
  });
  const notice = page.locator("[data-notices] .toast");
  await expect(notice).toBeVisible();
  const n = (await notice.boundingBox())!;
  for (const el of [commitButton(page), pushButton(page), message(page)]) {
    expect(overlaps(n, (await el.boundingBox())!)).toBe(false);
  }
  const side = (await page.locator('aside[aria-label="Side panel"]').boundingBox())!;
  expect(overlaps(n, side)).toBe(false);
  expect(await reachable(page, commitButton(page))).toBe(true);
});

test("a list that cannot be read says so once, with Retry; a later failure keeps the last list", async ({ gg }) => {
  const { page } = gg;
  const repo = gg.repoPath("commit");
  let failing = true;
  await page.route("**/invoke", async (route) => {
    const body = route.request().postDataJSON() as { cmd?: string } | null;
    if (failing && body?.cmd === "worktree_files") {
      await route.fulfill({ json: { err: { code: "git", message: "git status failed: the index is locked", detail: null } } });
      return;
    }
    await route.continue();
  });
  await page.goto("/");
  await open(page, repo);
  await page.keyboard.press("ControlOrMeta+k");
  const error = page.getByTestId("commit-read-error");
  await expect(error).toContainText("Could not read the changed files.");
  await expect(error).toContainText("the index is locked");
  // Said once: not again under the buttons.
  await expect(reason(page)).toHaveCount(0);
  await expect(page.getByText("the index is locked")).toHaveCount(1);
  await expect(commitButton(page)).toBeDisabled();

  failing = false;
  await page.getByTestId("commit-read-retry").click();
  await expect(error).toHaveCount(0);
  await expect(files(page).getByRole("option")).toHaveCount(6);

  // A later read fails: the list read before stays, the line says it could not be refreshed.
  failing = true;
  writeFileSync(path.join(repo, "later.txt"), "later\n");
  await expect(error).toContainText("Could not refresh the changed files.");
  await expect(files(page).getByRole("option")).toHaveCount(6);
  failing = false;
  await page.getByTestId("commit-read-retry").click();
  await expect(files(page).getByRole("option")).toHaveCount(7);
  await expect(error).toHaveCount(0);
});

test("conflicts left by a stash: no empty commit offered, the reason says what to do", async ({ gg }) => {
  const { page } = gg;
  const repo = gg.repoPath("conflicts");
  writeFileSync(path.join(repo, "app.txt"), "stashed change\n");
  gg.git("conflicts", "stash", "push", "-q");
  writeFileSync(path.join(repo, "app.txt"), "committed change\n");
  gg.git("conflicts", "commit", "-qam", "Change the app");
  try {
    gg.git("conflicts", "stash", "pop");
  } catch {
    // Stopped on the conflict.
  }
  await page.goto("/");
  await open(page, repo);
  await page.keyboard.press("ControlOrMeta+k");
  const row = files(page).locator('[role="option"][data-path="app.txt"]');
  await expect(row).toHaveAccessibleName(/Resolve it in your editor, then stage it \(git add\)\./);
  await message(page).fill("Not yet");
  await expect(page.getByTestId("commit-empty")).toHaveCount(0);
  await expect(reason(page)).toHaveText("Conflicted files cannot be committed: resolve them in your editor, then stage them (git add).");
  await expect(commitButton(page)).toBeDisabled();
});

/** Merges `branch` of the conflicts fixture into main, which stops on conflicts. */
function mergeStops(gg: GG, branch: string) {
  try {
    gg.git("conflicts", "merge", branch);
  } catch {
    // Stopped on conflicts.
  }
}

test("git's merge message goes into an empty field and does not outlive its merge; the user's own text stays", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("conflicts"));
  await page.keyboard.press("ControlOrMeta+k");
  await expect(message(page)).toHaveValue("");

  mergeStops(gg, "feature/x");
  await expect(message(page)).toHaveValue(/^Merge branch 'feature\/x'/);
  // Aborted: the message it offered, untouched, goes with it.
  gg.git("conflicts", "merge", "--abort");
  await expect(message(page)).toHaveValue("");

  // The next merge's own message, not the old one.
  mergeStops(gg, "wide");
  await expect(message(page)).toHaveValue(/^Merge branch 'wide'/);
  gg.git("conflicts", "merge", "--abort");
  await expect(message(page)).toHaveValue("");

  // Written by the user: kept whatever the merge does.
  mergeStops(gg, "feature/x");
  await expect(message(page)).toHaveValue(/^Merge branch 'feature\/x'/);
  await message(page).fill("My own words");
  gg.git("conflicts", "merge", "--abort");
  await page.keyboard.press("ControlOrMeta+r");
  await expect(page.getByTestId("conflict-banner")).toHaveCount(0);
  await expect(message(page)).toHaveValue("My own words");
});

test("Stash changes… is in the Commit tab's menu", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  await open(page, gg.repoPath("commit"));
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByTestId("commit-more").click();
  await page.getByRole("menuitem", { name: "Stash changes…" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(/stash/i);
});
