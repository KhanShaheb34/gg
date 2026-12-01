// Screenshots of Settings → About's update controls (the automatic checks and counting them)
// for the visual check, at 2x, in both themes, written to .screens/ (git-ignored), or
// GG_SCREENS_DIR. Run on demand:
//   GG_SCREENS=1 pnpm e2e updates-screens
import path from "node:path";
import { expect, test } from "./fixtures";

const OUT = process.env.GG_SCREENS_DIR ?? path.resolve(import.meta.dirname, "..", ".screens");

test.skip(!process.env.GG_SCREENS, "set GG_SCREENS=1 to take screenshots");
test.use({ viewport: { width: 1100, height: 720 }, deviceScaleFactor: 2 });

for (const theme of ["light", "dark"] as const) {
  test(`Settings → About, ${theme}`, async ({ gg }) => {
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    gg.updates.running("0.7.0");
    gg.updates.offer(null);
    await page.goto("/");
    await expect(page.getByRole("button", { name: "Open repository" }).first()).toBeVisible();
    await page.keyboard.press("ControlOrMeta+,");
    const sheet = page.getByTestId("settings");
    await sheet.getByRole("button", { name: "About", exact: true }).click();
    await expect(sheet.getByTestId("settings-update-status")).toHaveText(/^gg is up to date\./, { timeout: 15_000 });
    await sheet.getByTestId("settings-count-usage").scrollIntoViewIfNeeded();
    await page.mouse.move(1090, 710);
    await page.waitForTimeout(300);
    await page.screenshot({ path: path.join(OUT, `settings-updates-${theme}.png`), animations: "disabled" });
  });
}
