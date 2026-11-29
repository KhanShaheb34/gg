// The tab strip with more repositories than fit: the active tab always in view (chosen from
// anywhere, the window resized), the » menu of the tabs out of view with their folders, ⌘1–9
// bringing the tab they choose into view, long similar names keeping the end that tells them
// apart, and some empty bar left to drag the window by.
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, type GG, makeRepo, openFolder, test } from "./fixtures";

const SUFFIXES = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet", "kilo", "lima"];
const NAME = (s: string) => `octo-payments-service-${s}`;

/** Makes the twelve repositories with long, similar names and opens each in a tab, in order. */
async function openTwelve(gg: GG): Promise<string[]> {
  const { page } = gg;
  const parent = path.join(gg.home, "many");
  const dirs = SUFFIXES.map((s) =>
    makeRepo(
      NAME(s),
      (git, write) => {
        git("init", "-q", "-b", "main");
        write("a.txt", "a\n");
        git("add", "-A");
        git("commit", "-q", "-m", "First");
      },
      parent,
    ),
  );
  await page.goto("/");
  for (const dir of dirs) {
    page.once("dialog", (dialog) => dialog.accept(dir));
    await openFolder(page);
    await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
  }
  return dirs;
}

const strip = (page: Page) => page.getByRole("tablist", { name: "Open repositories" });
const tab = (page: Page, suffix: string) => page.getByRole("tab", { name: NAME(suffix), exact: true });

/** Whether `el` lies wholly within the strip's visible box. */
async function inView(page: Page, el: Locator): Promise<boolean> {
  const box = (await strip(page).boundingBox())!;
  const r = (await el.locator("xpath=..").boundingBox())!;
  return r.x >= box.x - 0.5 && r.x + r.width <= box.x + box.width + 0.5;
}

test("with twelve tabs in a narrow window the active one stays in view and the rest are a menu away", async ({ gg }) => {
  const { page } = gg;
  await page.setViewportSize({ width: 800, height: 500 });
  await openTwelve(gg);

  // The last opened is active and wholly in view; some are out of view, and the » menu says how many.
  await expect.poll(() => inView(page, tab(page, "lima"))).toBe(true);
  const more = page.getByTestId("tabs-more");
  await expect(more).toBeVisible();
  expect(await inView(page, tab(page, "alpha"))).toBe(false);

  // The menu lists the tabs out of view, each with its full name and its folder.
  await more.click();
  const menu = page.getByRole("menu");
  const alpha = menu.getByRole("menuitem").filter({ hasText: NAME("alpha") });
  await expect(alpha).toBeVisible();
  await expect(alpha).toContainText(`many${path.sep}${NAME("alpha")}`);
  await expect(menu.getByRole("menuitem").filter({ hasText: NAME("lima") })).toHaveCount(0);
  await alpha.click();
  await expect(tab(page, "alpha")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => inView(page, tab(page, "alpha"))).toBe(true);

  // ⌘9 chooses the last tab, out of view now: it comes into view.
  await page.getByRole("grid", { name: "Commits" }).focus();
  await page.keyboard.press("ControlOrMeta+9");
  await expect(tab(page, "lima")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => inView(page, tab(page, "lima"))).toBe(true);
  await page.keyboard.press("ControlOrMeta+1");
  await expect(tab(page, "alpha")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => inView(page, tab(page, "alpha"))).toBe(true);

  // Ctrl+Tab cycles to the next, which comes into view too.
  for (let i = 0; i < 6; i++) await page.keyboard.press("Control+Tab");
  await expect(tab(page, "golf")).toHaveAttribute("aria-selected", "true");
  await expect.poll(() => inView(page, tab(page, "golf"))).toBe(true);

  // Resized wider and back: still in view.
  await page.setViewportSize({ width: 1280, height: 500 });
  await expect.poll(() => inView(page, tab(page, "golf"))).toBe(true);
  await page.setViewportSize({ width: 800, height: 500 });
  await expect.poll(() => inView(page, tab(page, "golf"))).toBe(true);

  // The window can still be dragged by some empty bar.
  const drag = (await page.locator("header.bar .drag").boundingBox())!;
  expect(drag.width).toBeGreaterThanOrEqual(56);
});

test("long similar names keep the end that tells them apart; the whole name is the tab's name and tooltip", async ({ gg }) => {
  const { page } = gg;
  await page.setViewportSize({ width: 1280, height: 600 });
  const dirs = await openTwelve(gg);
  for (const s of ["alpha", "lima"]) {
    const name = tab(page, s).locator(".name");
    // Cut in the middle, the suffix shows.
    await expect(name).toHaveAttribute("data-shown", new RegExp(`…[\\w-]*${s}$`));
  }
  const holder = tab(page, "kilo").locator("xpath=..");
  await expect(holder).toHaveAttribute("title", new RegExp(`^${NAME("kilo")}\\n.*${NAME("kilo")}$`));
  expect(dirs).toHaveLength(12);
});
