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

/** Makes repositories `names` and opens each in a tab, in order. */
async function openRepos(gg: GG, names: string[]): Promise<void> {
  const { page } = gg;
  const parent = path.join(gg.home, "few");
  await page.goto("/");
  for (const name of names) {
    const dir = makeRepo(
      name,
      (git, write) => {
        git("init", "-q", "-b", "main");
        write("a.txt", "a\n");
        git("add", "-A");
        git("commit", "-q", "-m", "First");
      },
      parent,
    );
    page.once("dialog", (dialog) => dialog.accept(dir));
    await openFolder(page);
    await expect(page.getByRole("tab", { name, exact: true })).toHaveAttribute("aria-selected", "true");
  }
}

const order = (page: Page) => strip(page).getByRole("tab").evaluateAll((els) => els.map((el) => el.getAttribute("aria-label")));

/** Waits for every tab to be at rest in its place (none drawn away from it, none sliding). */
async function settled(page: Page): Promise<void> {
  await expect
    .poll(() =>
      strip(page)
        .locator(".tab")
        .evaluateAll((els) => els.every((el) => getComputedStyle(el).transform === "none" && el.getAnimations().length === 0 && !el.hasAttribute("data-lifted"))),
    )
    .toBe(true);
}

/** Presses on a tab's middle, moves the pointer by `dx` in steps, and lets go unless `hold`. */
async function dragTab(page: Page, name: string, dx: number, hold = false): Promise<void> {
  await settled(page);
  const box = (await page.getByRole("tab", { name, exact: true }).boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 12 });
  if (!hold) await page.mouse.up();
}

test("a tab dragged along the strip takes the place it is dropped on, and keeps it after a restart", async ({ gg }) => {
  const { page } = gg;
  await page.setViewportSize({ width: 1280, height: 600 });
  await openRepos(gg, ["apple", "banana", "cherry"]);
  await expect.poll(() => order(page)).toEqual(["apple", "banana", "cherry"]);
  const width = (await page.getByRole("tab", { name: "cherry", exact: true }).boundingBox())!.width;

  // Mid-drag, the neighbours it passed step aside; nothing is moved yet.
  await dragTab(page, "apple", width * 2.5, true);
  await expect(strip(page)).toHaveAttribute("data-dragging", "");
  expect(await order(page)).toEqual(["apple", "banana", "cherry"]);
  await page.mouse.up();
  await expect.poll(() => order(page)).toEqual(["banana", "cherry", "apple"]);
  await expect(strip(page)).not.toHaveAttribute("data-dragging");
  // Dropping does not choose the tab: the active one stays what it was.
  await expect(page.getByRole("tab", { name: "cherry", exact: true })).toHaveAttribute("aria-selected", "true");
  // The tabs come to rest at their new places.
  await settled(page);

  // A press that hardly moves is a click: it chooses the tab, moves nothing.
  await dragTab(page, "banana", 2);
  await expect(page.getByRole("tab", { name: "banana", exact: true })).toHaveAttribute("aria-selected", "true");
  expect(await order(page)).toEqual(["banana", "cherry", "apple"]);

  // Escape mid-drag puts the tab back.
  await dragTab(page, "apple", -width * 2, true);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await expect.poll(() => order(page)).toEqual(["banana", "cherry", "apple"]);
  await expect(page.getByRole("tab", { name: "banana", exact: true })).toHaveAttribute("aria-selected", "true");

  // Leftwards, to the front.
  await dragTab(page, "apple", -width * 3);
  await expect.poll(() => order(page)).toEqual(["apple", "banana", "cherry"]);

  // The order is the session's: reopened in it.
  await dragTab(page, "banana", width * 2);
  await expect.poll(() => order(page)).toEqual(["apple", "cherry", "banana"]);
  await page.reload();
  await expect.poll(() => order(page)).toEqual(["apple", "cherry", "banana"]);
  await expect(page.getByRole("tab", { name: "banana", exact: true })).toHaveAttribute("aria-selected", "true");
});

test("the focused tab moves with the command key, Shift and an arrow, keeping the focus", async ({ gg }) => {
  const { page } = gg;
  await openRepos(gg, ["apple", "banana", "cherry"]);
  const cherry = page.getByRole("tab", { name: "cherry", exact: true });
  await cherry.focus();
  await page.keyboard.press("ControlOrMeta+Shift+ArrowLeft");
  await expect.poll(() => order(page)).toEqual(["apple", "cherry", "banana"]);
  await page.keyboard.press("ControlOrMeta+Shift+ArrowLeft");
  await expect.poll(() => order(page)).toEqual(["cherry", "apple", "banana"]);
  await expect(cherry).toBeFocused();
  // At the end of the strip it stays.
  await page.keyboard.press("ControlOrMeta+Shift+ArrowLeft");
  expect(await order(page)).toEqual(["cherry", "apple", "banana"]);
  await page.keyboard.press("ControlOrMeta+Shift+ArrowRight");
  await expect.poll(() => order(page)).toEqual(["apple", "cherry", "banana"]);
  await expect(cherry).toBeFocused();
  await expect(cherry).toHaveAttribute("aria-selected", "true");
});

test("with tabs out of view, a tab dragged to the strip's edge scrolls it along", async ({ gg }) => {
  const { page } = gg;
  await page.setViewportSize({ width: 800, height: 500 });
  await openTwelve(gg);
  // The last tab is in view at the right; dragged to the strip's left edge and held there,
  // the strip scrolls back to its start, and the tab lands first.
  const box = (await strip(page).boundingBox())!;
  const lima = (await tab(page, "lima").boundingBox())!;
  await page.mouse.move(lima.x + lima.width / 2, lima.y + lima.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 4, lima.y + lima.height / 2, { steps: 20 });
  await expect.poll(() => strip(page).evaluate((el) => el.scrollLeft)).toBe(0);
  await page.mouse.up();
  await expect.poll(async () => (await order(page))[0]).toBe(NAME("lima"));
  await expect(page.getByTestId("tabs-more")).toBeVisible();
});

test("the command key with Shift and T reopens the tabs closed, the last first, each where it was", async ({ gg }) => {
  const { page } = gg;
  await openRepos(gg, ["apple", "banana", "cherry"]);
  await page.getByRole("tab", { name: "banana", exact: true }).click();
  await page.keyboard.press("ControlOrMeta+w");
  await expect.poll(() => order(page)).toEqual(["apple", "cherry"]);
  await page.getByRole("tab", { name: "apple", exact: true }).click();
  await page.keyboard.press("ControlOrMeta+w");
  await expect.poll(() => order(page)).toEqual(["cherry"]);

  await page.keyboard.press("ControlOrMeta+Shift+T");
  await expect.poll(() => order(page)).toEqual(["apple", "cherry"]);
  await expect(page.getByRole("tab", { name: "apple", exact: true })).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ControlOrMeta+Shift+T");
  await expect.poll(() => order(page)).toEqual(["apple", "banana", "cherry"]);
  await expect(page.getByRole("tab", { name: "banana", exact: true })).toHaveAttribute("aria-selected", "true");
  // Nothing more to reopen: nothing happens.
  await page.keyboard.press("ControlOrMeta+Shift+T");
  await page.keyboard.press("ControlOrMeta+Shift+T");
  expect(await order(page)).toEqual(["apple", "banana", "cherry"]);
});
