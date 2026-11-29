// Small controls take the pointer over at least 24 × 24 px, drawn as they were: a tab's close, a
// notice's dismiss, the search arrows and close, the AI button, the side panel's small buttons,
// a worktree's change count, a conflicted file's name, a recent repository's remove.
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, openFolder, test } from "./fixtures";

test.use({ viewport: { width: 1280, height: 800 } });

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

/**
 * The size, as drawn, and whether every point of the 24 × 24 px square centred on `el` (just
 * inside its edges) reaches `el` itself.
 */
async function target(el: Locator): Promise<{ drawn: { w: number; h: number }; reaches: boolean; misses: string[] }> {
  return el.evaluate((node) => {
    const r = node.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    // Just inside the square's edges (the browser rounds a point to the pixel it falls in).
    const half = 11.4;
    const points = [-half, 0, half].flatMap((dx) => [-half, 0, half].map((dy) => [cx + dx, cy + dy]));
    const misses = points.filter(([x, y]) => {
      const hit = document.elementFromPoint(x, y);
      return !(hit !== null && (hit === node || node.contains(hit)));
    });
    return { drawn: { w: r.width, h: r.height }, reaches: misses.length === 0, misses: misses.map(([x, y]) => `${x - cx},${y - cy}: ${document.elementFromPoint(x, y)?.className}`) };
  });
}

async function expectTarget(el: Locator, drawnUnder24 = true) {
  await expect(el).toBeVisible();
  const t = await target(el);
  if (drawnUnder24) expect(Math.min(t.drawn.w, t.drawn.h)).toBeLessThan(24);
  expect(t.misses).toEqual([]);
}

test("small controls take the pointer over 24 × 24 px, drawn as before", async ({ gg }) => {
  const { page } = gg;
  await page.goto("/");
  const repo = gg.repoPath("commit");
  await open(page, repo);

  // A tab's close (shown on hover).
  const tab = page.getByRole("tab", { name: "commit", exact: true }).locator("xpath=..");
  await tab.hover();
  await expectTarget(tab.locator(".close"));

  // The search's arrows and close.
  await page.keyboard.press("ControlOrMeta+f");
  await page.keyboard.type("Start");
  for (const name of ["Previous match", "Next match", "Close search"]) {
    await expectTarget(page.getByRole("button", { name: new RegExp(`^${name}`) }));
  }
  await page.keyboard.press("Escape");

  // The Commit tab: the AI button and the panel's ⋯.
  await page.keyboard.press("ControlOrMeta+k");
  await expectTarget(page.getByTestId("commit-ai"));
  await expectTarget(page.getByTestId("commit-more"));

  // A worktree's change count.
  await page.getByTestId("side-tab-worktrees").click();
  await expectTarget(page.getByRole("grid", { name: "Worktrees" }).locator(".changes").first());

  // A notice's dismiss.
  await page.evaluate(async () => {
    const { toast } = await import("/src/lib/state/app.svelte.ts");
    toast("info", "Nothing much happened");
  });
  await expectTarget(page.getByRole("button", { name: "Dismiss notification" }));
});

test("a conflicted file's name in the banner and a recent repository's remove take 24 px", async ({ gg }) => {
  const { page } = gg;
  try {
    gg.git("conflicts", "merge", "feature/x");
  } catch {
    // Stopped on conflicts.
  }
  await page.goto("/");
  await open(page, gg.repoPath("conflicts"));
  const banner = page.getByTestId("conflict-banner");
  // Its line drawn 18 px tall; its box (padding the margin takes back) 24, its rows 24 apart,
  // so no file's area takes another's.
  const app = (await banner.getByRole("button", { name: "app.txt", exact: true }).boundingBox())!;
  const style = (await banner.getByRole("button", { name: "style.css", exact: true }).boundingBox())!;
  expect(app.height).toBeGreaterThanOrEqual(24);
  expect(style.y - app.y).toBeGreaterThanOrEqual(24);
  expect(await banner.getByRole("button", { name: "app.txt", exact: true }).evaluate((el) => getComputedStyle(el).lineHeight)).toBe("18px");

  // Closed: the start page lists it among the recent ones, with its remove.
  await page.keyboard.press("ControlOrMeta+w");
  await expect(page.getByTestId("welcome")).toBeVisible();
  const recent = page.getByTestId("welcome").locator("li").filter({ hasText: "conflicts" }).first();
  await recent.hover();
  await expectTarget(recent.locator(".remove"));
});
