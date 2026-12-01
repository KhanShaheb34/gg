// Creating a GitHub repository for a repository with no remote, end to end against the real
// core and the devserver's fake `gh` (never the real one, never the network; nothing is ever
// made on GitHub). The fake's `repo create` adds `origin` itself, as gh does, with an address
// git's `insteadOf` sends to a bare repository beside the fixture, so gg's push lands on disk.
// Where it is offered (the Pull request tab, the toolbar's Publish to GitHub, ⌘⇧↑, the
// Repository menu's call), the dialog's keys and checks, what it does, how each failure reads,
// Stop, an unborn branch, a repository with an origin already, and the 800×500 window.
import { rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, type GG, openFolder, test } from "./fixtures";

test.use({ viewport: { width: 1200, height: 760 } });

const SHOP = "my shop";

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("tab", { name: path.basename(dir), exact: true })).toHaveAttribute("aria-selected", "true");
}

const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });
const label = (page: Page, name: string) => grid(page).locator(`[data-ref="${name}"]`).first();
const dialog = (page: Page) => page.getByRole("dialog", { name: "Create a repository on GitHub" });
const field = (page: Page, id: string) => dialog(page).getByTestId(`repo-create-${id}`);
const primary = (page: Page) => dialog(page).locator("button.primary");
const notice = (page: Page, text: string | RegExp) => page.locator("[data-notices] .toast", { hasText: text });
const panel = (page: Page) => page.getByTestId("pr-panel");
const pill = (page: Page) => page.getByTestId("sync-publish-github");

/** gh signed in as octo, a member of acme (who may create repositories there) and of readers (who may not). */
function signedIn(gg: GG) {
  gg.gh.reply(
    "gql-owners",
    0,
    JSON.stringify({
      data: {
        viewer: {
          login: "octo",
          organizations: {
            nodes: [
              { login: "acme", viewerCanCreateRepositories: true },
              { login: "readers", viewerCanCreateRepositories: false },
            ],
          },
        },
      },
    }),
  );
}

/** The fake `repo create` makes `owner/name`: it adds `origin` as gh does, and prints the page. */
function makes(gg: GG, owner: string, name: string) {
  gg.gh.run("repo-create", `git remote add origin https://github.com/${owner}/${name}.git\n`);
  gg.gh.reply("repo-create", 0, `https://github.com/${owner}/${name}\n`);
  gg.gh.reply("pr-list", 0, "[]");
  gg.gh.reply("pr-list-head", 0, "[]");
  gg.gh.reply("repo-view", 0, JSON.stringify({ defaultBranchRef: { name: "main" } }));
}

const creates = (gg: GG) => gg.gh.calls().filter((c) => c[0] === "repo" && c[1] === "create");
const remotes = (gg: GG, name = SHOP) => gg.git(name, "remote").trim();

/** Opens the no-remote fixture and the dialog from the Pull request tab. */
async function fromTab(gg: GG) {
  const { page } = gg;
  signedIn(gg);
  await page.goto("/");
  await open(page, gg.repoPath(SHOP));
  await page.getByTestId("side-tab-pr").click();
  const none = panel(page).getByTestId("pr-none");
  await expect(none).toHaveAttribute("data-why", "no_remote");
  await panel(page).getByTestId("pr-create-repo").click();
  await expect(dialog(page)).toBeVisible();
  await expect(field(page, "owner")).toHaveValue("octo");
}

test("no remote: the Pull request tab offers it; the dialog starts on the name, the folder's made valid, Private; Esc leaves nothing", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  await page.goto("/");
  await open(page, gg.repoPath(SHOP));
  await page.getByTestId("side-tab-pr").click();
  const none = panel(page).getByTestId("pr-none");
  await expect(none).toContainText("This repository has no remote.");
  await expect(none).toContainText("Create it on GitHub, through gh, to push it and open pull requests from here.");
  const button = panel(page).getByTestId("pr-create-repo");
  await expect(button).toHaveText("Create repository on GitHub…");
  await button.click();

  await expect(dialog(page)).toBeVisible();
  const name = field(page, "name");
  await expect(name).toBeFocused();
  await expect(name).toHaveValue("my-shop");
  await expect(field(page, "owner")).toHaveValue("octo");
  expect(await field(page, "owner").locator("option").allTextContents()).toEqual(["octo (you)", "acme"]);
  await expect(field(page, "hint")).toHaveText("→ github.com/octo/my-shop · added here as origin");
  const visibility = field(page, "visibility");
  await expect(visibility.getByRole("radio", { name: "Private" })).toHaveAttribute("aria-checked", "true");
  await expect(field(page, "visibility-note")).toHaveText("Only you and those you give access can see it.");
  await expect(field(page, "push")).toBeChecked();
  await expect(field(page, "push-row")).toContainText("Push main");
  await expect(field(page, "push-row")).toContainText("Its upstream becomes origin/main.");
  await expect(primary(page)).toHaveText("Create repository");
  await expect(primary(page)).toBeEnabled();

  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  // Only the read-only question about the accounts: nothing made, nothing written.
  expect(creates(gg)).toEqual([]);
  expect(gg.gh.calls().every((c) => c[0] === "api" && c.some((a) => a.includes("GgOwners")))).toBe(true);
  expect(remotes(gg)).toBe("");
  // The focus is back where it was.
  await expect(panel(page).getByTestId("pr-create-repo")).toBeFocused();
});

test("checked as typed; Enter makes it (private, described) and pushes; the tab, Push/Pull and the graph follow at once", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  makes(gg, "octo", "my-shop");
  await page.goto("/");
  await open(page, gg.repoPath(SHOP));
  // The toolbar offers it where Push and Pull go.
  await expect(pill(page)).toHaveText("Publish to GitHub");
  await expect(pill(page)).toHaveAccessibleName("Publish main to GitHub…");
  await pill(page).click();
  await expect(dialog(page)).toBeVisible();
  await expect(field(page, "owner")).toHaveValue("octo");

  const name = field(page, "name");
  await name.fill("my shop");
  await expect(field(page, "hint")).toHaveText("A name cannot have a space in it: GitHub takes letters, digits, ., - and _.");
  await expect(name).toHaveAttribute("aria-invalid", "true");
  await expect(primary(page)).toBeDisabled();
  await name.press("Enter");
  await name.fill("shop.git");
  await expect(field(page, "hint")).toHaveText("A name cannot end in .git.");
  await name.fill("");
  await expect(field(page, "hint")).toHaveText("Name the repository.");
  await expect(primary(page)).toBeDisabled();
  expect(creates(gg)).toEqual([]);

  await name.fill("my-shop");
  await expect(name).not.toHaveAttribute("aria-invalid", "true");
  await field(page, "description").fill("Sells cats, purrs on command");
  await field(page, "description").press("Enter");

  await expect(dialog(page)).toHaveCount(0);
  const done = notice(page, "Created octo/my-shop on GitHub");
  await expect(done).toContainText("Pushed main to origin, its upstream now.");
  expect(creates(gg)).toEqual([
    ["repo", "create", "octo/my-shop", "--private", "--description=Sells cats, purrs on command", "--source=.", "--remote", "origin"],
  ]);
  await done.getByRole("button", { name: "Open on GitHub" }).click();
  await expect.poll(() => gg.launches().some((l) => l.includes("https://github.com/octo/my-shop"))).toBe(true);

  // Without a reload: the remote's branch in the graph, Push and Pull in the toolbar, the tab.
  // Level with it: one pill, naming the remote too.
  await expect(label(page, "main")).toContainText("origin");
  await expect(pill(page)).toHaveCount(0);
  await expect(page.getByTestId("sync-push")).toHaveAccessibleName("Push to origin/main");
  await page.getByTestId("side-tab-pr").click();
  await expect(panel(page).getByTestId("pr-create-repo")).toHaveCount(0);
  await expect(panel(page).getByTestId("pr-none")).not.toHaveAttribute("data-why", "no_remote");
  // On disk, where github.com/octo/my-shop leads.
  const bare = path.join(path.dirname(gg.repoPath(SHOP)), "my-shop-octo.git");
  expect(gg.gitAt(bare, "rev-parse", "main").trim()).toBe(gg.git(SHOP, "rev-parse", "main").trim());
});

test("⌘⇧↑ with no remote opens it too; an organisation, Public, no push: just that", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  makes(gg, "acme", "my-shop");
  await page.goto("/");
  await open(page, gg.repoPath(SHOP));
  await grid(page).focus();
  await page.keyboard.press("ControlOrMeta+Shift+ArrowUp");
  await expect(dialog(page)).toBeVisible();
  await expect(field(page, "owner")).toHaveValue("octo");
  await field(page, "owner").selectOption("acme");
  await expect(field(page, "hint")).toHaveText("→ github.com/acme/my-shop · added here as origin");
  await field(page, "visibility").getByRole("radio", { name: "Public" }).click();
  await expect(field(page, "visibility-note")).toHaveText("Anyone on the internet can see it.");
  await field(page, "push").uncheck();
  await expect(field(page, "push-row")).toContainText("Nothing is pushed: push it later.");
  await primary(page).click();
  await expect(notice(page, "Created acme/my-shop on GitHub")).toContainText("It is this repository's origin; nothing was pushed.");
  expect(creates(gg)).toEqual([["repo", "create", "acme/my-shop", "--public", "--source=.", "--remote", "origin"]]);
  // Nothing pushed: Publish (to a remote now) offers the push.
  await expect(page.getByTestId("sync-publish")).toHaveAccessibleName("Publish main to a remote…");
});

test("each failure says what happened and what to do, beside the field it is about; nothing is added", async ({ gg }) => {
  const { page } = gg;
  await fromTab(gg);
  const name = field(page, "name");

  // The name: GitHub has one.
  gg.gh.reply("repo-create", 1, "", "GraphQL: Name already exists on this account (createRepository)\n");
  await primary(page).click();
  await expect(field(page, "hint")).toHaveText("octo/my-shop exists on GitHub already. Choose another name.");
  await expect(name).toBeFocused();
  await expect(name).toHaveAttribute("aria-invalid", "true");
  await expect(primary(page)).toBeDisabled();
  await name.fill("my-shop-2");
  await expect(field(page, "hint")).toHaveText("→ github.com/octo/my-shop-2 · added here as origin");

  // The owner: an organisation that does not let octo create repositories.
  await field(page, "owner").selectOption("acme");
  gg.gh.reply(
    "repo-create",
    1,
    "",
    "GraphQL: octo does not have the correct permissions to execute `CreateRepository` (createRepository)\n",
  );
  await primary(page).click();
  await expect(field(page, "hint")).toContainText("You cannot create repositories in acme. GitHub refused: an owner of acme can allow it, or choose another owner.");
  await expect(field(page, "owner")).toBeFocused();
  await expect(field(page, "owner")).toHaveAttribute("aria-invalid", "true");

  // No connection, signed out: a box, the form as it was for another try.
  await field(page, "owner").selectOption("octo");
  gg.gh.reply("repo-create", 1, "", "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n");
  await primary(page).click();
  const failure = field(page, "failure");
  await expect(failure).toContainText("github.com could not be reached");
  await expect(failure).toContainText("Nothing was created. Check the connection, then try again.");
  await expect(failure.getByText("What gh said")).toBeVisible();
  gg.gh.reply("repo-create", 4, "", "To get started with GitHub CLI, please run:  gh auth login\n");
  await primary(page).click();
  await expect(failure).toContainText("gh is not signed in to github.com");
  await expect(failure).toContainText("Run gh auth login in a terminal, then try again.");
  await expect(primary(page)).toBeEnabled();

  expect(creates(gg)).toHaveLength(4);
  expect(remotes(gg)).toBe("");
});

test("the accounts: signed out or no gh says so, with Try again; Create waits for an owner", async ({ gg }) => {
  const { page } = gg;
  gg.gh.reply("gql-owners", 4, "", "To get started with GitHub CLI, please run:  gh auth login\n");
  await page.goto("/");
  await open(page, gg.repoPath(SHOP));
  await pill(page).click();
  const problem = field(page, "owners-problem");
  await expect(problem).toHaveAttribute("data-state", "signed_out");
  await expect(problem).toContainText("gh is not signed in");
  await expect(problem).toContainText("gh is not signed in to github.com. Run gh auth login in a terminal, then try again.");
  await expect(primary(page)).toBeDisabled();
  await expect(field(page, "name")).toBeFocused();

  signedIn(gg);
  await field(page, "owners-retry").click();
  await expect(field(page, "owner")).toHaveValue("octo");
  await expect(problem).toHaveCount(0);
  await expect(primary(page)).toBeEnabled();
  // The button that had the focus is gone: the name has it, and Esc still closes.
  await expect(field(page, "name")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);

  gg.gh.uninstall();
  await pill(page).click();
  await expect(problem).toHaveAttribute("data-state", "no_gh");
  await expect(problem).toContainText("The GitHub CLI (gh) was not found");
  await expect(problem.getByRole("button", { name: "Get the GitHub CLI" })).toBeVisible();
  await expect(primary(page)).toBeDisabled();
  expect(creates(gg)).toEqual([]);
});

test("made, but the push failed: it says the repository exists, keeps origin; Retry push can be stopped, and finishes it", async ({ gg }) => {
  const { page } = gg;
  makes(gg, "octo", "my-shop");
  // Where github.com/octo/my-shop leads is gone: the push fails.
  const bare = path.join(path.dirname(gg.repoPath(SHOP)), "my-shop-octo.git");
  rmSync(bare, { recursive: true, force: true });
  await fromTab(gg);
  await primary(page).click();

  await expect(field(page, "made")).toContainText("octo/my-shop is on GitHub, as this repository’s origin.");
  const failure = field(page, "failure");
  await expect(failure).toContainText("Created octo/my-shop on GitHub, but the push failed");
  await expect(primary(page)).toHaveText("Retry push");
  await expect(dialog(page).getByRole("button", { name: "Close" })).toBeVisible();
  await expect(field(page, "name")).toHaveAttribute("readonly", "");
  expect(remotes(gg)).toBe("origin");

  gg.gitAt(path.dirname(bare), "init", "-q", "--bare", "-b", "main", bare);
  // Stop holds for the push too: a hook that takes its time, stopped part way.
  const hook = path.join(gg.repoPath(SHOP), ".git", "hooks", "pre-push");
  writeFileSync(hook, "#!/bin/sh\nsleep 30\n", { mode: 0o755 });
  await primary(page).click();
  await expect(primary(page)).toHaveText("Pushing…");
  await dialog(page).getByRole("button", { name: "Stop" }).click();
  await expect(failure).toContainText("Stopped");
  await expect(primary(page)).toHaveText("Retry push");
  expect(remotes(gg)).toBe("origin");
  rmSync(hook);
  await primary(page).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(notice(page, "Created octo/my-shop on GitHub")).toContainText("Pushed main to origin");
  expect(creates(gg)).toHaveLength(1);
  await expect(label(page, "main")).toContainText("origin");
});

test("Stop while gh works: it says GitHub may have made it, with its page to look at; nothing added. Reduce Motion holds the spinner", async ({ gg }) => {
  const { page } = gg;
  await page.emulateMedia({ reducedMotion: "reduce" });
  gg.gh.slow("repo-create", 30);
  await fromTab(gg);
  await primary(page).click();
  const progress = field(page, "progress");
  await expect(progress).toContainText("Creating octo/my-shop on github.com…");
  expect(await progress.locator(".spin").evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
  await expect(primary(page)).toHaveText("Creating…");
  await expect(field(page, "name")).toHaveAttribute("readonly", "");
  // gh is at work (asked, not answered).
  await expect.poll(() => creates(gg).length).toBe(1);
  await dialog(page).getByRole("button", { name: "Stop" }).click();

  const failure = field(page, "failure");
  await expect(failure).toContainText("Stopped");
  await expect(failure).toContainText("GitHub may have created octo/my-shop before gh was stopped: look there before trying again.");
  await failure.getByRole("button", { name: "Look on GitHub" }).click();
  await expect.poll(() => gg.launches().some((l) => l.includes("https://github.com/octo/my-shop"))).toBe(true);
  await expect(primary(page)).toHaveText("Create repository");
  expect(remotes(gg)).toBe("");
});

test("an unborn branch: Push is off and says why; the repository is made empty", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  makes(gg, "octo", "empty");
  // Where github.com/octo/empty leads, on disk: nothing reaches the network.
  const bare = path.join(path.dirname(gg.repoPath("empty")), "empty-octo.git");
  gg.gitAt(path.dirname(bare), "init", "-q", "--bare", "-b", "main", bare);
  gg.git("empty", "config", `url.${bare}.insteadOf`, "https://github.com/octo/empty.git");
  await page.goto("/");
  await open(page, gg.repoPath("empty"));
  await expect(pill(page)).toBeVisible();
  await pill(page).click();
  await expect(field(page, "name")).toHaveValue("empty");
  await expect(field(page, "push")).not.toBeChecked();
  await expect(field(page, "push")).toBeDisabled();
  await expect(field(page, "push-row")).toContainText("main has no commits yet: the repository starts empty. Push once you commit.");
  await primary(page).click();
  await expect(notice(page, "Created octo/empty on GitHub")).toBeVisible();
  expect(remotes(gg, "empty")).toBe("origin");
});

test("with an origin already, it is not offered; asked from the menu, it says why", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  await page.goto("/");
  await open(page, gg.repoPath("small"));
  await expect(page.getByTestId("branch-sync")).toBeVisible();
  await expect(pill(page)).toHaveCount(0);
  // The Repository menu's item, as its event runs it.
  await page.evaluate(async () => {
    const { openRepoCreate } = await import("/src/lib/state/repoCreate.svelte.ts");
    const { app } = await import("/src/lib/state/app.svelte.ts");
    const { findRepoView } = await import("/src/lib/state/repo.svelte.ts");
    openRepoCreate(findRepoView(app.activeRepoId!)!, true);
  });
  const said = notice(page, "This repository has a remote named origin already");
  await expect(said).toContainText("A GitHub repository is created for one that has none.");
  await expect(dialog(page)).toHaveCount(0);
});

test("gh signed in to two hosts: the host is chosen too", async ({ gg }) => {
  const { page } = gg;
  signedIn(gg);
  // A repository open on another GitHub host (gh has credentials stored for it).
  gg.gh.reply("auth-token", 0, "");
  const bare = path.join(path.dirname(gg.repoPath("small")), "small-origin.git");
  gg.git("small", "remote", "set-url", "origin", "https://ghe.example.com/team/small.git");
  // Where that address leads, on disk: nothing reaches the network.
  gg.git("small", "config", `url.${bare}.insteadOf`, "https://ghe.example.com/team/small.git");
  await page.goto("/");
  await open(page, gg.repoPath("small"));
  await open(page, gg.repoPath(SHOP));
  await pill(page).click();
  const host = field(page, "host");
  await expect(host).toHaveValue("github.com");
  expect(await host.locator("option").allTextContents()).toEqual(["github.com", "ghe.example.com"]);
  await host.selectOption("ghe.example.com");
  await expect(field(page, "hint")).toHaveText("→ ghe.example.com/octo/my-shop · added here as origin");
});

test.describe("at the window's least size", () => {
  test.use({ viewport: { width: 800, height: 500 } });

  test("the dialog fits 800×500, its buttons in view", async ({ gg }) => {
    const { page } = gg;
    signedIn(gg);
    await page.goto("/");
    await open(page, gg.repoPath(SHOP));
    await pill(page).click();
    await expect(field(page, "owner")).toHaveValue("octo");
    const box = (await dialog(page).boundingBox())!;
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(500);
    expect(box.x + box.width).toBeLessThanOrEqual(800);
    const button = (await primary(page).boundingBox())!;
    expect(button.y + button.height).toBeLessThanOrEqual(500);
    // Nothing of the form hidden behind a scroll.
    const body = dialog(page).locator(".body");
    expect(await body.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);
  });
});
