// Screenshots of the diff view's syntax colours for the visual check, at 2x, in both themes,
// written to .screens/ (git-ignored), or GG_SCREENS_DIR. Run on demand:
//   GG_SCREENS=1 pnpm e2e syntax-screens
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, makeRepo, openFolder, test } from "./fixtures";
import { replyFiles } from "./inboxData";
import { answer, run, threads, view } from "./prDetailsData";
import { SYNTAX_FILES, syntaxRepo } from "./syntax-fixture";

const OUT = process.env.GG_SCREENS_DIR ?? path.resolve(import.meta.dirname, "..", ".screens");

test.skip(!process.env.GG_SCREENS, "set GG_SCREENS=1 to take screenshots");
test.use({ viewport: { width: 1180, height: 760 }, deviceScaleFactor: 2 });

async function shoot(page: Page, name: string, theme: string) {
  await page.mouse.move(2, 750);
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(OUT, `syntax-${name}-${theme}.png`), animations: "disabled" });
}

/** Shows `file` of the Commit tab, its colours come. */
async function show(page: Page, file: string) {
  await page.getByTestId("commit-files").locator(`[role="option"][data-path="${file}"] .path`).click();
  await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", file);
  await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible();
}

for (const theme of ["light", "dark"] as const) {
  test(`syntax colours, ${theme}`, async ({ gg }) => {
    test.setTimeout(120_000);
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    const dir = makeRepo("shop", syntaxRepo, path.join(gg.home, "more"));
    await page.goto("/");
    page.once("dialog", (dialog) => dialog.accept(dir));
    await openFolder(page);
    await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
    await page.keyboard.press("ControlOrMeta+k");
    const names: Record<string, string> = {
      "src/cart.ts": "typescript",
      "src/lib.rs": "rust",
      "src/Cart.svelte": "svelte",
      "tools/report.py": "python",
      "package.json": "json",
      "docs/guide.md": "markdown",
      "scripts/build.sh": "shell",
    };
    for (const file of Object.keys(SYNTAX_FILES)) {
      await show(page, file);
      await shoot(page, names[file], theme);
    }
    await show(page, "src/cart.ts");
    await page.getByTestId("diff-wrap").click();
    await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
    await page.setViewportSize({ width: 460, height: 760 });
    await shoot(page, "typescript-wrapped", theme);
    await page.getByTestId("diff-wrap").click();
    await page.setViewportSize({ width: 800, height: 500 });
    await shoot(page, "typescript-800x500", theme);
  });

  test(`syntax colours of a pull request's file, ${theme}`, async ({ gg }) => {
    test.setTimeout(120_000);
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    const patch = [
      "@@ -10,7 +10,8 @@ export function parse(text: string): Token[] {",
      "   const out: Token[] = [];",
      "   // Each word, and where it starts.",
      "-  for (const m of text.matchAll(/\\w+/g)) {",
      "+  for (const m of text.matchAll(/[\\w-]+/g)) {",
      "     out.push({ word: m[0], at: m.index ?? 0 });",
      "   }",
      "+  if (out.length === 0) throw new Error(\"nothing to parse\");",
      "   return out;",
      " }",
    ].join("\n");
    replyFiles(gg, 31, [[{ filename: "src/parser.ts", status: "modified", additions: 2, deletions: 1, changes: 3, patch }]]);
    gg.git("prs", "switch", "-q", "fix/typo");
    gg.gh.reply(
      "pr-list",
      0,
      JSON.stringify([
        {
          number: 31,
          title: "Fix a typo",
          url: "https://github.com/octo/cat/pull/31",
          isDraft: false,
          headRefName: "fix/typo",
          baseRefName: "main",
          headRepositoryOwner: { id: "X", login: "octo" },
          isCrossRepository: false,
        },
      ]),
    );
    gg.gh.reply("pr-list-head", 0, "[]");
    gg.gh.reply("repo-view", 0, JSON.stringify({ defaultBranchRef: { name: "main" } }));
    answer(gg, 31, view(31, { review: "APPROVED", checks: [run("macos-latest", "passing")] }), threads([]));
    await page.goto("/");
    page.once("dialog", (dialog) => dialog.accept(gg.repoPath("prs")));
    await openFolder(page);
    await page.getByRole("button", { name: "Refresh", exact: true }).click();
    await expect(page.locator("button.pr-chip[data-pr='31']").first()).toBeVisible();
    await page.getByRole("grid", { name: "Commits" }).focus();
    await page.keyboard.press("ControlOrMeta+Shift+P");
    await page.locator('[data-testid="pr-file"][data-path="src/parser.ts"]').click();
    await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", "src/parser.ts");
    await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible();
    await shoot(page, "pull-request", theme);
  });
}
