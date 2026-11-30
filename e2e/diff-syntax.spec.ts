// The diff view's syntax colours against the real core: they come after the lines (a second
// answer), and nothing moves when they do (each row's box the same, wrapped or not), a
// selection stays, and a copy takes the same text; a changed part cuts through a token; the
// inks are the theme's; the setting off asks for none and shows none, on again colours the
// file shown.
import path from "node:path";
import type { Page, Route } from "@playwright/test";
import { expect, makeRepo, openFolder, test } from "./fixtures";
import { syntaxRepo } from "./syntax-fixture";

test.use({ viewport: { width: 1280, height: 800 } });

const body = (page: Page) => page.getByTestId("diff-body");
const coloured = (page: Page) => body(page).locator("[class*='syn-']");

async function openShop(page: Page, home: string) {
  const dir = makeRepo("shop", syntaxRepo, path.join(home, "more"));
  await page.goto("/");
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
  await page.keyboard.press("ControlOrMeta+k");
}

async function show(page: Page, file: string) {
  await page.getByTestId("commit-files").locator(`[role="option"][data-path="${file}"] .path`).click();
  await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", file);
  await body(page).locator(".row:not(.hunk)").first().waitFor();
}

/** Holds the core's colours (diff_syntax) until `release` is called; counts the asks. */
async function holdColours(page: Page) {
  const held: Route[] = [];
  let asked = 0;
  let holding = true;
  await page.route("**/invoke", async (route) => {
    const body = route.request().postData() ?? "";
    if (!body.includes('"cmd":"diff_syntax"')) return route.fallback();
    asked++;
    if (holding) held.push(route);
    else await route.fallback();
  });
  return {
    asked: () => asked,
    release: async () => {
      holding = false;
      for (const r of held.splice(0)) await r.fallback();
    },
  };
}

/** Every row's box and its text cell's width, and the lines' text. */
const boxes = (page: Page) =>
  body(page).evaluate((el) =>
    [...el.querySelectorAll<HTMLElement>("[data-row]")].map((r) => {
      const b = r.getBoundingClientRect();
      const t = r.querySelector(".text")?.getBoundingClientRect();
      return { row: r.dataset.row, x: b.x, y: b.y, w: b.width, h: b.height, tw: t?.width ?? 0, text: r.textContent };
    }),
  );

/** Selects from `from` characters into the first added line to `to` into the second. */
const select = (page: Page, from: number, to: number) =>
  body(page).evaluate(
    (el, [a, b]) => {
      const cells = [...el.querySelectorAll<HTMLElement>(".row.add .text")];
      const point = (cell: HTMLElement, offset: number): [Node, number] => {
        const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
        let left = offset;
        while (walk.nextNode()) {
          const n = walk.currentNode as Text;
          if (left <= n.length) return [n, left];
          left -= n.length;
        }
        return [cell, 0];
      };
      const [p, q] = [point(cells[0], a), point(cells[1], b)];
      window.getSelection()!.setBaseAndExtent(p[0], p[1], q[0], q[1]);
    },
    [from, to],
  );

const copied = (page: Page) =>
  page.evaluate(() => {
    let got = "";
    const take = (e: ClipboardEvent) => (got = e.clipboardData?.getData("text/plain") ?? "");
    document.addEventListener("copy", take);
    document.execCommand("copy");
    document.removeEventListener("copy", take);
    return got;
  });

for (const wrap of [false, true]) {
  test(`colours come after the lines and nothing moves: rows, a selection, a copy${wrap ? ", wrapped" : ""}`, async ({ gg }) => {
    const { page } = gg;
    if (wrap) await page.setViewportSize({ width: 1000, height: 700 });
    const hold = await holdColours(page);
    await openShop(page, gg.home);
    if (wrap) {
      await show(page, "src/lib.rs");
      await page.getByTestId("diff-wrap").click();
      await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
    }
    await show(page, "src/cart.ts");
    // The lines are there before their colours.
    await expect.poll(() => hold.asked()).toBeGreaterThan(0);
    await expect(coloured(page)).toHaveCount(0);
    await page.waitForTimeout(200);
    const before = await boxes(page);
    if (wrap) expect(before.some((b) => b.h > 20), "a wrapped row").toBe(true);
    await select(page, 2, 5);
    const selected = await page.evaluate(() => window.getSelection()!.toString());
    const copy = await copied(page);
    expect(copy.length).toBeGreaterThan(5);
    await hold.release();
    await expect(coloured(page).first()).toBeVisible();
    await page.waitForTimeout(200);
    expect(await boxes(page)).toEqual(before);
    expect(await page.evaluate(() => window.getSelection()!.toString())).toBe(selected);
    expect(await copied(page)).toBe(copy);
    // ⌘A copies every line's own text, as before.
    await body(page).focus();
    await page.keyboard.press("ControlOrMeta+a");
    const all = await copied(page);
    expect(all).toContain('export const EMPTY = "nothing in the cart";');
    expect(all).not.toMatch(/^[+-]/m);
  });
}

test("a changed part cuts through a token: the string's colour on both sides of it, the mark over it", async ({ gg }) => {
  const { page } = gg;
  await openShop(page, gg.home);
  await show(page, "src/cart.ts");
  await expect(coloured(page).first()).toBeVisible();
  const row = body(page).locator(".row.add", { hasText: "nothing in the cart" });
  // "nothing in the cart": the changed part "in the cart" inside the string.
  await expect(row.locator(".word.syn-string")).toHaveText("in the cart");
  await expect(row.locator(".syn-string").first()).toHaveText('"nothing ');
  await expect(row.locator(".syn-keyword").first()).toHaveText("export");
  await expect(row.locator(".text")).toHaveText('export const EMPTY = "nothing in the cart";');
});

for (const theme of ["light", "dark"] as const) {
  test(`the inks are the ${theme} theme's`, async ({ gg }) => {
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    await openShop(page, gg.home);
    await show(page, "src/lib.rs");
    await expect(coloured(page).first()).toBeVisible();
    const inks = await page.evaluate(() => {
      const css = getComputedStyle(document.documentElement);
      const want = (name: string) => {
        const probe = document.createElement("span");
        probe.style.color = css.getPropertyValue(name);
        document.body.append(probe);
        const c = getComputedStyle(probe).color;
        probe.remove();
        return c;
      };
      const got = (sel: string) => {
        const el = document.querySelector(`[data-testid="diff-body"] ${sel}`);
        return el ? getComputedStyle(el).color : null;
      };
      return {
        keyword: [got(".syn-keyword"), want("--syn-keyword")],
        comment: [got(".syn-comment:not(.word)"), want("--syn-comment")],
        number: [got(".syn-number"), want("--syn-number")],
      };
    });
    for (const [name, [got, want]] of Object.entries(inks)) expect(got, name).toBe(want);
  });
}

test("off in the settings: no colours asked for or shown; on again, the file shown is coloured", async ({ gg }) => {
  const { page } = gg;
  const hold = await holdColours(page);
  await hold.release();
  await openShop(page, gg.home);
  await show(page, "src/lib.rs");
  await expect(coloured(page).first()).toBeVisible();
  await page.keyboard.press("ControlOrMeta+,");
  const toggle = page.getByTestId("settings-diff-syntax");
  await expect(toggle).toBeChecked();
  await toggle.uncheck();
  await expect(coloured(page)).toHaveCount(0);
  await page.keyboard.press("Escape");
  // What was asked for before (the neighbours coloured ahead too) has come back by now.
  await page.waitForTimeout(500);
  const asked = hold.asked();
  await show(page, "src/cart.ts");
  await show(page, "src/lib.rs");
  await page.waitForTimeout(300);
  await expect(coloured(page)).toHaveCount(0);
  expect(hold.asked(), "no colours asked for").toBe(asked);
  // Kept across a reload.
  await page.reload();
  await expect(page.getByRole("grid", { name: "Commits" })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+,");
  await expect(page.getByTestId("settings-diff-syntax")).not.toBeChecked();
  await page.getByTestId("settings-diff-syntax").check();
  await page.keyboard.press("Escape");
  await page.keyboard.press("ControlOrMeta+k");
  await show(page, "src/lib.rs");
  await expect(coloured(page).first()).toBeVisible();
});
