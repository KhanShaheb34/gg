// Notices and copying: the same notice again is one notice with how many times; at most three
// show; ⌘C with a commit selected in the graph copies its hash (said beside it), never while
// text is selected or a field has the focus.
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, openFolder, test } from "./fixtures";

const toasts = (page: Page) => page.locator("[data-notices] .toast");
const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });

async function say(page: Page, kind: "info" | "error", message: string) {
  await page.evaluate(
    async ([k, m]) => {
      const { toast } = await import("/src/lib/state/app.svelte.ts");
      toast(k as "info" | "error", m);
    },
    [kind, message],
  );
}

test("the same notice again is one, counted; at most three show, the newest", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  for (let i = 0; i < 3; i++) await say(page, "error", "This folder is not a git repository");
  await expect(toasts(page)).toHaveCount(1);
  await expect(toasts(page).getByTestId("toast-count")).toHaveText("×3");
  await expect(toasts(page)).toContainText("(3 times)");
  for (const m of ["First thing", "Second thing", "Third thing", "Fourth thing"]) await say(page, "info", m);
  await expect(toasts(page)).toHaveCount(3);
  await expect(toasts(page).last()).toContainText("Fourth thing");
  await expect(toasts(page).first()).toContainText("Second thing");
});

test("⌘C with a commit selected copies its hash, said beside it; not while text is selected or in a field", async ({ gg, context }) => {
  const { page } = gg;
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.goto("/");
  const dir = gg.repoPath("small");
  page.once("dialog", (d) => d.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  const row = grid(page).locator('[role="row"]', { hasText: "Add part 17" });
  await row.click();
  await page.keyboard.press("ControlOrMeta+c");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(gg.git("small", "rev-parse", "HEAD~3").trim());
  await expect(page.getByTestId("copied")).toHaveText("Copied");
  await expect(toasts(page)).toHaveCount(0);

  // A field has the focus: its own ⌘C.
  await page.evaluate(() => navigator.clipboard.writeText("before"));
  await page.keyboard.press("ControlOrMeta+f");
  await page.keyboard.type("part");
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+c");
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("part");
  await page.keyboard.press("Escape");

  // Text selected (the details' message): that is what is copied.
  await page.evaluate(() => navigator.clipboard.writeText("before"));
  await grid(page).focus();
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="details-message"]') ?? document.querySelector(".subject")!;
    const r = document.createRange();
    r.selectNodeContents(el);
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(r);
  });
  await page.keyboard.press("ControlOrMeta+c");
  expect(await page.evaluate(() => navigator.clipboard.readText())).not.toBe(gg.git("small", "rev-parse", "HEAD~3").trim());
});
