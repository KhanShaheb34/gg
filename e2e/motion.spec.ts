// Reduce Motion: with it on, nothing turns, pulses or slides; the busy states keep their still
// ring and their words. With it off, the spinners turn as before.
import type { Page } from "@playwright/test";
import { expect, type GG, test } from "./fixtures";
import { MIX, replyInbox } from "./inboxData";

/** The Pull requests page's Refresh, held busy by a slow gh, and its icon's computed animation. */
async function heldRefresh(gg: GG) {
  const { page } = gg;
  replyInbox(gg, MIX);
  gg.gh.slow("gql-inbox", 4);
  await page.goto("/");
  await page.getByTestId("inbox-button").click();
  const refresh = page.getByTestId("inbox-refresh");
  await expect(refresh).toHaveAttribute("aria-busy", "true");
  return refresh.locator("svg");
}

const animation = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => {
    const s = getComputedStyle(el);
    return { name: s.animationName, count: s.animationIterationCount };
  });

test("with Reduce Motion on, a busy icon stays still and nothing animates", async ({ gg }) => {
  const { page } = gg;
  await page.emulateMedia({ reducedMotion: "reduce" });
  const icon = await heldRefresh(gg);
  await expect(icon).toHaveClass(/spinning/);
  expect(await icon.evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
  // Nothing anywhere on the page animates or transitions.
  const moving = await page.evaluate(() =>
    [...document.querySelectorAll("*")]
      .filter((el) => {
        const s = getComputedStyle(el);
        const t = s.transitionDuration.split(",").some((d) => parseFloat(d) > 0);
        return s.animationName !== "none" || t;
      })
      .map((el) => el.tagName + "." + el.getAttribute("class")),
  );
  expect(moving).toEqual([]);
  // Its words still say it is busy.
  await expect(page.getByTestId("inbox-refresh")).toHaveAttribute("aria-busy", "true");
});

test("with Reduce Motion off, the busy icon turns", async ({ gg }) => {
  const { page } = gg;
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await heldRefresh(gg);
  expect(await animation(page, '[data-testid="inbox-refresh"] svg')).toEqual({ name: "spin", count: "infinite" });
});
