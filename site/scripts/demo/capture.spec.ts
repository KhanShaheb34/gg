// Films the demo video's shots: the real app, driven through the story in the fixture
// repository (repo.ts), captured as still images at three device pixels per CSS pixel, with
// where everything is (manifest.json), into site/.demo/shots/<theme>/ (git-ignored). The film
// itself is put together from them by render.mjs. Run through film.sh.
//
// Nothing here reaches the network: gh and the AI tool are the tests' stand-ins, the remote is
// a bare repository on disk, and every request that is not to this computer is refused.
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, openFolder, test } from "../../../e2e/fixtures";
import { replyFiles } from "../../../e2e/inboxData";
import { answer, comment, review, run, threads, view } from "../../../e2e/prDetailsData";
import { APP, FPS, SCROLL } from "./timeline.mjs";
import { makeShop, REPO } from "./repo";

const OUT = path.resolve(import.meta.dirname, "..", "..", ".demo", "shots");
const THEMES = (process.env.GG_DEMO_THEME ?? "dark,light").split(",");
const BRANCH = "add-coupons";
const PR = 128;
const PR_TITLE = "Add coupons";
const MESSAGE =
  "Apply coupons to the cart total\n\nA coupon takes a percentage off before tax. The total is\nrounded once, at the end, so a long cart never drifts by a cent.\n";

test.use({ viewport: { width: APP.w, height: APP.h }, deviceScaleFactor: APP.dpr, ggDevserverArgs: ["--pr-details-every-ms", "0"] });

type Rect = { x: number; y: number; w: number; h: number };

for (const theme of THEMES as ("dark" | "light")[]) {
  test(`film, ${theme}`, async ({ gg }) => {
    const { page } = gg;
    const dir = path.join(OUT, theme);
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
    const rects: Record<string, Rect> = {};
    const seqs: Record<string, { rect: Rect; files: string[] }> = {};
    const shots: string[] = [];

    // ---- helpers -----------------------------------------------------------------------
    const box = async (target: Locator): Promise<Rect> => {
      const b = (await target.boundingBox())!;
      return { x: b.x, y: b.y, w: b.width, h: b.height };
    };
    const mark = async (name: string, target: Locator) => (rects[name] = await box(target));
    /** Two frames drawn, so what was just asked for is on screen. */
    const settle = () => page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    let mouse = { x: 2, y: APP.h - 2 };
    const moveTo = async (x: number, y: number) => {
      mouse = { x, y };
      await page.mouse.move(x, y);
    };
    const over = async (target: Locator, dx = 0.5, dy = 0.5) => {
      const b = await box(target);
      await moveTo(b.x + b.w * dx, b.y + b.h * dy);
    };
    const still = async (name: string) => {
      await settle();
      await page.waitForTimeout(120);
      await page.screenshot({ path: path.join(dir, `${name}.png`), animations: "disabled" });
      shots.push(name);
    };
    /** `name` with the pointer where it is, and `name~` with it out of the way (nothing hovered). */
    const shoot = async (name: string) => {
      await still(name);
      const at = mouse;
      await page.mouse.move(2, APP.h - 2);
      await still(`${name}~`);
      await page.mouse.move(at.x, at.y);
      await settle();
    };
    /** One turn of whatever spins inside `region`, a frame at a time: `period` ms as film frames. */
    const turn = async (name: string, region: Rect, period: number) => {
      const files: string[] = [];
      const frames = Math.round((period / 1000) * FPS);
      for (let i = 0; i < frames; i++) {
        await page.evaluate((t) => {
          for (const a of document.getAnimations()) {
            if (a.effect?.getComputedTiming().iterations !== Infinity) continue;
            a.pause();
            a.currentTime = t;
          }
        }, (i * 1000) / FPS);
        await settle();
        const file = `${name}-${String(i).padStart(3, "0")}.png`;
        await page.screenshot({ path: path.join(dir, file), clip: { x: region.x, y: region.y, width: region.w, height: region.h } });
        files.push(file);
      }
      await page.evaluate(() => document.getAnimations().forEach((a) => a.play()));
      seqs[name] = { rect: region, files };
    };
    const quiet = (target: Locator) => target.evaluate((el) => (el as HTMLElement).click());

    // ---- the stage ---------------------------------------------------------------------
    await page.context().route("**", (route) => {
      const host = new URL(route.request().url()).hostname;
      return host === "127.0.0.1" || host === "localhost" ? route.continue() : route.abort();
    });
    const gitconfig = path.join(gg.home, "gitconfig");
    writeFileSync(gitconfig, "");
    const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith("GH_") && !k.startsWith("GITHUB_") && !["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"].includes(k)));
    const repo = makeShop(path.join(gg.home, "repos"), { ...env, GIT_CONFIG_GLOBAL: gitconfig, GIT_CONFIG_NOSYSTEM: "1", GIT_TERMINAL_PROMPT: "0", LC_ALL: "C" });

    gg.gh.reply("pr-list", 0, "[]");
    gg.gh.reply("pr-list-head", 0, "[]");
    gg.gh.reply("repo-view", 0, JSON.stringify({ defaultBranchRef: { name: "main" } }));
    gg.ai.install("claude");

    await page.emulateMedia({ colorScheme: theme, reducedMotion: "no-preference" });
    await page.goto("/");
    page.once("dialog", (d) => d.accept(repo));
    await openFolder(page);
    const grid = page.getByRole("grid", { name: "Commits" });
    await expect(grid.locator('[data-index="1"] .subject')).not.toBeEmpty();
    await page.evaluate(async () => {
      const { api } = await import("/src/lib/ipc.ts");
      const { app } = await import("/src/lib/state/app.svelte.ts");
      app.settings = await api.updateSettings({ aiNoticeSeen: ["claude", "codex"] });
    });
    // As the app is on macOS: the tab bar leaves room for the window's own buttons, which the
    // film draws where macOS puts them (tauri.conf.json's trafficLightPosition).
    await page.locator("header.bar").evaluate((el) => el.classList.add("traffic-lights"));
    await page.keyboard.press("ControlOrMeta+k");
    const files = page.getByTestId("commit-files");
    await expect(page.getByTestId("commit-count")).toHaveText("3 of 3 files ticked");
    await page.getByTestId("commit-message").evaluate((el) => (el as HTMLTextAreaElement).blur());
    const side = page.locator('[data-region="side-panel"]');
    await mark("side", side);
    await mark("grid", grid);

    // ---- 1. the graph, and a glide through its history ---------------------------------
    await moveTo(2, APP.h - 2);
    await still("graph~");
    const scroller = await grid.evaluateHandle((el) => {
      const all = [el, ...el.querySelectorAll("*")] as HTMLElement[];
      return all.find((e) => e.scrollHeight > e.clientHeight + 40 && getComputedStyle(e).overflowY !== "visible" && getComputedStyle(e).overflowY !== "hidden")!;
    });
    const view0 = await scroller.evaluate((el) => {
      const r = (el as HTMLElement).getBoundingClientRect();
      return { x: r.x, y: r.y, w: r.width, h: r.height };
    });
    rects.scroller = view0;
    const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
    const glide: string[] = [];
    const frame = async (top: number) => {
      await scroller.evaluate((el, y) => ((el as HTMLElement).scrollTop = y), top);
      await settle();
      const file = `glide-${String(glide.length).padStart(3, "0")}.png`;
      await page.screenshot({ path: path.join(dir, file), clip: { x: view0.x, y: view0.y, width: view0.w, height: view0.h } });
      glide.push(file);
    };
    const down = Math.round(SCROLL.down * FPS);
    const up = Math.round(SCROLL.up * FPS);
    for (let i = 1; i <= down; i++) await frame(SCROLL.px * ease(i / down));
    for (let i = 1; i <= up; i++) await frame(SCROLL.px * (1 - ease(i / up)));
    seqs.glide = { rect: view0, files: glide };
    await scroller.evaluate((el) => ((el as HTMLElement).scrollTop = 0));

    // ---- 2. a file's diff, in the graph's place ----------------------------------------
    const cart = files.locator('[role="option"][data-path="src/cart.ts"] .path');
    await mark("file", cart);
    await over(cart);
    await still("file-hover");
    await page.mouse.down();
    await page.mouse.up();
    await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", "src/cart.ts");
    await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible();
    await mark("diff", page.getByTestId("diff-view"));
    await mark("diffBody", page.getByTestId("diff-body"));
    await shoot("diff");
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("diff-view")).toHaveCount(0);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await shoot("back");

    // ---- 3. the message, written by the AI tool, and the commit ------------------------
    const ai = page.getByTestId("commit-ai");
    await mark("ai", ai);
    await over(ai);
    await still("ai-hover");
    gg.ai.reply("claude", 0, MESSAGE, "", 45_000);
    await page.mouse.down();
    await page.mouse.up();
    await expect(ai).toHaveAttribute("data-state", "running");
    await shoot("writing");
    const message = page.getByTestId("commit-message");
    const head = await box(page.getByTestId("commit-ai-cancel"));
    const aiNow = await box(ai);
    await turn("writing-spin", { x: head.x - 4, y: Math.min(head.y, aiNow.y) - 4, w: aiNow.x + aiNow.w - head.x + 8, h: Math.max(head.h, aiNow.h) + 8 }, 800);
    // The stand-in answers at once from here on: stop the slow call and ask again.
    await quiet(page.getByTestId("commit-ai-cancel"));
    await expect(ai).toHaveAttribute("data-state", "ready");
    gg.ai.reply("claude", 0, MESSAGE);
    await page.mouse.down();
    await page.mouse.up();
    await expect(message).toHaveValue(/Apply coupons/);
    await message.evaluate((el) => (el as HTMLTextAreaElement).blur());
    await shoot("written");

    const commit = page.getByRole("button", { name: "Commit", exact: true });
    await mark("commit", commit);
    await over(commit);
    await still("commit-hover");
    await page.mouse.down();
    await page.mouse.up();
    await expect(grid.locator('[data-index="0"] .subject')).toHaveText("Apply coupons to the cart total");
    await expect(page.locator("[data-notices] .toast")).toHaveCount(1);
    await shoot("committed");
    await quiet(page.locator('[data-notices] [aria-label="Dismiss notification"]').first());
    await expect(page.locator("[data-notices] .toast")).toHaveCount(0);
    await shoot("committed-quiet");

    // ---- 4. the branch's right-click menu ----------------------------------------------
    const label = grid.locator(`[data-ref="${BRANCH}"]`).first().locator(".name");
    await mark("label", label);
    const lb = await box(label);
    // Low on the label, so the menu that opens there lies over the details' author line (the
    // one place an email address would show); checked below.
    await moveTo(lb.x + 34, lb.y + lb.h - 3);
    rects.labelPoint = { x: mouse.x, y: mouse.y, w: 0, h: 0 };
    await still("label-hover");
    await page.mouse.down({ button: "right" });
    await page.mouse.up({ button: "right" });
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    await mark("menu", menu);
    const email = await box(page.getByTestId("details-author").locator(".email"));
    const m = rects.menu;
    if (!(email.x >= m.x && email.x + email.w <= m.x + m.w && email.y >= m.y && email.y + email.h <= m.y + m.h))
      throw new Error(`the menu ${JSON.stringify(m)} does not cover the author's address ${JSON.stringify(email)}`);
    await still("menu");
    const items = menu.getByRole("menuitem");
    const names = await items.allInnerTexts();
    const wanted = names.findIndex((n) => n.startsWith("Create pull request"));
    for (let i = 0; i <= wanted; i++) {
      const item = items.nth(i);
      rects[`item${i}`] = await box(item);
      await over(item, 0.42);
      await still(`menu-${i}`);
    }
    rects.itemCount = { x: wanted, y: 0, w: 0, h: 0 };
    await page.mouse.down();
    await page.mouse.up();
    const panel = page.getByTestId("pr-panel");
    await expect(panel.getByTestId("pr-title")).toHaveValue(PR_TITLE);
    const create = panel.getByRole("button", { name: "Push and create PR" });
    await expect(create).toBeEnabled();
    await quiet(page.getByRole("button", { name: "Close details" }));
    await expect(page.getByTestId("commit-details")).toHaveCount(0);
    await panel.getByTestId("pr-title").evaluate((el) => (el as HTMLInputElement).blur());
    await shoot("form");

    // ---- 5. the pull request, and its checks -------------------------------------------
    const pr = { number: PR, title: PR_TITLE, url: `https://github.com/${REPO}/pull/${PR}`, isDraft: false, headRefName: BRANCH, baseRefName: "main", headRepositoryOwner: { id: "X", login: REPO.split("/")[0] }, isCrossRepository: false };
    const body = "- Add the coupon model\n- Parse coupon codes\n- Apply coupons to the cart total";
    const changed = [
      { filename: "src/cart.ts", status: "modified", additions: 8, deletions: 4, changes: 12, patch: "" },
      { filename: "src/coupon.ts", status: "added", additions: 16, deletions: 0, changes: 16, patch: "" },
      { filename: "tests/cart.test.ts", status: "modified", additions: 5, deletions: 0, changes: 5, patch: "" },
    ];
    gg.gh.reply("pr-create", 0, `${pr.url}\n`);
    gg.gh.slow("pr-create", 8);
    replyFiles(gg, PR, [changed]);
    answer(gg, PR, { ...view(PR, { merge: "UNSTABLE", checks: [run("test", "running", 25_000), run("lint", "running", 25_000), run("build", "running", 25_000)] }), body }, threads([]));
    await mark("create", create);
    await over(create);
    await still("create-hover");
    await page.mouse.down();
    await page.mouse.up();
    await expect(panel.getByTestId("pr-step")).toContainText("Creating the pull request");
    gg.gh.reply("pr-list", 0, JSON.stringify([pr]));
    gg.gh.reply("pr-list-head", 0, JSON.stringify([pr]));
    await shoot("creating");
    await expect(page.getByTestId("pr-view")).toBeVisible({ timeout: 30_000 });
    await expect(page.getByTestId("pr-merge-status")).toHaveText("Checks running");
    await expect(grid.locator(`button.pr-chip[data-pr="${PR}"]`).first()).toBeVisible();
    await shoot("running");
    await turn("running-spin", await box(page.getByTestId("pr-view")), 1100);
    answer(
      gg,
      PR,
      {
        ...view(PR, {
          review: "APPROVED",
          checks: [run("test", "passing", 80_000), run("lint", "passing", 30_000), run("build", "passing", 65_000)],
          comments: [comment("1", "tomas-reyes", "Rounding once at the end is the right call. Thanks for the test.", 1)],
          reviews: [review("R1", "tomas-reyes", "", "APPROVED", 1)],
        }),
        body,
      },
      threads([]),
    );
    await quiet(page.getByTestId("pr-refresh"));
    await expect(page.getByTestId("pr-merge-status")).toHaveText("Ready to merge");
    await shoot("passing");

    writeFileSync(path.join(dir, "manifest.json"), JSON.stringify({ theme, app: APP, rects, seqs, shots, menu: names }, null, 2));
  });
}
