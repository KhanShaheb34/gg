// Screenshots of creating a GitHub repository for the visual check, at 2x, in both themes,
// written to .screens/ (git-ignored), or GG_SCREENS_DIR: the Pull request tab of a repository
// with no remote, the dialog (as it opens, a name GitHub would not take, at work, a failure,
// made but not pushed) and the window after. The fake gh only; nothing is made anywhere. Run
// on demand:
//   GG_SCREENS=1 pnpm e2e repo-create-screens
import { rmSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";

const OUT = process.env.GG_SCREENS_DIR ?? path.resolve(import.meta.dirname, "..", ".screens");

test.skip(!process.env.GG_SCREENS, "set GG_SCREENS=1 to take screenshots");
test.use({ viewport: { width: 1100, height: 720 }, deviceScaleFactor: 2 });
test.setTimeout(120_000);

const SHOP = "my shop";
const dialog = (page: Page) => page.getByRole("dialog", { name: "Create a repository on GitHub" });
const field = (page: Page, id: string) => dialog(page).getByTestId(`repo-create-${id}`);
const primary = (page: Page) => dialog(page).locator("button.primary");

async function shoot(page: Page, name: string, theme: string) {
  await page.mouse.move(1090, 710);
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(OUT, `repo-create-${name}-${theme}.png`), animations: "disabled" });
}

/** The fake `repo create` makes octo/my-shop from now on: it adds `origin` as gh does. */
function makes(gg: GG) {
  gg.gh.run("repo-create", "git remote add origin https://github.com/octo/my-shop.git\n");
  gg.gh.reply("repo-create", 0, "https://github.com/octo/my-shop\n");
}

function ready(gg: GG) {
  gg.gh.reply(
    "gql-owners",
    0,
    JSON.stringify({ data: { viewer: { login: "octo", organizations: { nodes: [{ login: "acme", viewerCanCreateRepositories: true }] } } } }),
  );
  gg.gh.reply("pr-list", 0, "[]");
  gg.gh.reply("pr-list-head", 0, "[]");
  gg.gh.reply("repo-view", 0, JSON.stringify({ defaultBranchRef: { name: "main" } }));
}

async function openShop(gg: GG) {
  const { page } = gg;
  await page.goto("/");
  const dir = gg.repoPath(SHOP);
  page.once("dialog", (d) => d.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

for (const theme of ["light", "dark"] as const) {
  test(`creating a repository on GitHub, ${theme}`, async ({ gg }) => {
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    ready(gg);
    await openShop(gg);

    // The Pull request tab of a repository with no remote, with the button.
    await page.getByTestId("side-tab-pr").click();
    await expect(page.getByTestId("pr-create-repo")).toBeVisible();
    await shoot(page, "pr-tab", theme);

    // The dialog as it opens; a name GitHub would not take.
    await page.getByTestId("pr-create-repo").click();
    await expect(field(page, "owner")).toHaveValue("octo");
    await shoot(page, "dialog", theme);
    await field(page, "name").fill("my shop");
    await shoot(page, "invalid", theme);
    await field(page, "name").fill("my-shop");
    await field(page, "description").fill("Sells cats, purrs on command");

    // A failure: the name taken (beside the name), then no connection (a box).
    gg.gh.reply("repo-create", 1, "", "GraphQL: Name already exists on this account (createRepository)\n");
    await primary(page).click();
    await expect(field(page, "hint")).toContainText("exists on GitHub already");
    await shoot(page, "taken", theme);
    await field(page, "name").fill("my-shop");
    gg.gh.reply("repo-create", 1, "", "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n");
    await primary(page).click();
    await expect(field(page, "failure")).toBeVisible();
    await shoot(page, "failed", theme);

    // At work: gh takes its time.
    makes(gg);
    gg.gh.slow("repo-create", 4);
    await primary(page).click();
    await expect(field(page, "progress")).toBeVisible();
    await shoot(page, "working", theme);
    await expect(dialog(page)).toHaveCount(0, { timeout: 20_000 });

    // Done: the notice, Push/Pull in the toolbar, origin beside main in the graph.
    await expect(page.locator("[data-notices] .toast", { hasText: "Created octo/my-shop on GitHub" })).toBeVisible();
    await expect(page.getByTestId("sync-push")).toBeVisible();
    await shoot(page, "done", theme);
  });

  test(`made, the push failed, ${theme}`, async ({ gg }) => {
    const { page } = gg;
    await page.emulateMedia({ colorScheme: theme });
    ready(gg);
    makes(gg);
    rmSync(path.join(path.dirname(gg.repoPath(SHOP)), "my-shop-octo.git"), { recursive: true, force: true });
    await openShop(gg);
    await page.getByTestId("sync-publish-github").click();
    await expect(field(page, "owner")).toHaveValue("octo");
    await primary(page).click();
    await expect(field(page, "made")).toBeVisible();
    await shoot(page, "push-failed", theme);
  });
}
