// Screenshots of the diff view for the visual check, at 2x, in both themes, written to
// .screens/ (git-ignored), or GG_SCREENS_DIR. Run on demand:
//   GG_SCREENS=1 pnpm e2e diff-screens
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, openFolder, test } from "./fixtures";

const OUT = process.env.GG_SCREENS_DIR ?? path.resolve(import.meta.dirname, "..", ".screens");

test.skip(!process.env.GG_SCREENS, "set GG_SCREENS=1 to take screenshots");
test.use({ viewport: { width: 1180, height: 760 }, deviceScaleFactor: 2 });

async function shoot(page: Page, name: string, theme: string, clip?: { x: number; y: number; width: number; height: number }) {
  await page.mouse.move(2, 750);
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(OUT, `diff-${name}-${theme}.png`), animations: "disabled", ...(clip ? { clip } : {}) });
}

const file = (page: Page, p: string) => page.getByTestId("commit-files").locator(`[role="option"][data-path="${p}"]`);

async function show(page: Page, p: string) {
  await file(page, p).locator(".path").click();
  await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", p);
  await expect(page.getByTestId("diff-loading")).toHaveCount(0);
}

for (const theme of ["light", "dark"] as const) {
  test(`the diff view, ${theme}`, async ({ gg }) => {
    test.setTimeout(120_000);
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    await page.goto("/");
    page.once("dialog", (dialog) => dialog.accept(gg.repoPath("diffs")));
    await openFolder(page);
    await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
    await page.keyboard.press("ControlOrMeta+k");
    await show(page, "src/cart.ts");
    await shoot(page, "modified", theme);
    // The Commit tab's row marked as the current one, close up.
    const panel = (await page.locator('[data-region="side-panel"]').boundingBox())!;
    await shoot(page, "current-row", theme, { x: panel.x, y: panel.y, width: panel.width, height: 320 });
    await show(page, "docs/notes.md");
    await shoot(page, "renamed", theme);
    await show(page, "todo.md");
    await shoot(page, "untracked", theme);
    await show(page, "logo.png");
    await shoot(page, "binary", theme);
    await show(page, "big.txt");
    await shoot(page, "too-large", theme);
    await show(page, "crlf.txt");
    await shoot(page, "crlf", theme);
    await show(page, "long.txt");
    await page.getByTestId("diff-body").evaluate((el) => (el.scrollTop = el.scrollHeight / 2));
    await shoot(page, "long-mid", theme);
    await show(page, "wide.ts");
    await shoot(page, "wide", theme);
    await page.getByTestId("diff-wrap").click();
    await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
    await shoot(page, "wrapped", theme);
    await show(page, "src/cart.ts");
    await shoot(page, "modified-wrapped", theme);
    await page.getByTestId("diff-wrap").click();

    // The least window: the side panel lies over the changes.
    await page.setViewportSize({ width: 800, height: 500 });
    await shoot(page, "modified-800x500", theme);
    const side = page.locator('[data-region="side-panel"]');
    for (let i = 0; i < 2 && !(await side.isVisible()); i++) await page.keyboard.press("ControlOrMeta+b");
    await expect(side).toBeVisible();
    await shoot(page, "modified-800x500-panel-over", theme);
    await page.setViewportSize({ width: 1180, height: 760 });

    // A commit's file (a merge's: against its first parent).
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("diff-view")).toBeHidden();
    await page.getByRole("grid", { name: "Commits" }).locator('[role="row"]', { hasText: "Merge branch" }).first().click();
    await page.getByTestId("commit-details").locator('[data-file="src/coupon.ts"]').click();
    await expect(page.getByTestId("diff-against")).toBeVisible();
    await shoot(page, "commit-merge", theme);
    await page.keyboard.press("Escape");
    await page.getByRole("grid", { name: "Commits" }).locator('[role="row"]', { hasText: "Price the cart" }).first().click();
    await page.getByTestId("commit-details").locator('[data-file="src/cart.ts"]').click();
    await expect(page.getByTestId("diff-body")).toBeVisible();
    await shoot(page, "commit", theme);
  });
}
