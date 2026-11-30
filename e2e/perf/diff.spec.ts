// The diff view's two budgets, in Chromium against the e2e harness's gg-devserver (a debug
// build of the core). Runs only with GG_PERF=1 (see playwright.config.ts):
//
//   GG_PERF=1 pnpm e2e e2e/perf/diff
//
// 1. A 300-line diff shows within 100 ms of the click: from the click (in the page, by
//    performance.now) to the frame after its lines are in the page, twenty times, opening two
//    files of the Commit tab in turn (each a read by the core and git).
// 2. A 50,000-line diff scrolls without dropped frames: once loaded, it is scrolled top to
//    bottom over 5 s (unwrapped, then wrapped) while every requestAnimationFrame delta is
//    recorded; the main thread's long tasks (over 50 ms) are counted too.
// This measures Chromium, not the WKWebView the macOS app ships with.
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, makeRepo, openFolder, test } from "../fixtures";

test.skip(process.env.GG_PERF !== "1", "performance run: set GG_PERF=1");
test.use({ viewport: { width: 1280, height: 800 } });

async function open(page: Page, dir: string) {
  page.once("dialog", (dialog) => dialog.accept(dir));
  await openFolder(page);
  await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
}

const pct = (xs: number[], p: number) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor((p / 100) * s.length))];
};

test("a 300-line diff shows within 100 ms of the click", async ({ gg }, info) => {
  test.setTimeout(120_000);
  const { page } = gg;
  const dir = makeRepo(
    "perf300",
    (git, write) => {
      git("init", "-q", "-b", "main");
      for (const f of ["a.ts", "b.ts"]) write(f, Array.from({ length: 150 }, (_, i) => `export const value${i} = ${i};`).join("\n") + "\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      for (const f of ["a.ts", "b.ts"]) write(f, Array.from({ length: 150 }, (_, i) => `export const value${i} = ${i * 2}; // ${f}`).join("\n") + "\n");
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="a.ts"]')).toBeVisible();
  const times: number[] = [];
  for (let i = 0; i < 21; i++) {
    const file = i % 2 === 0 ? "a.ts" : "b.ts";
    const ms = await page.evaluate(async (p) => {
      const row = document.querySelector<HTMLElement>(`[data-testid="commit-files"] [data-path="${p}"] .path`)!;
      const t0 = performance.now();
      row.click();
      await new Promise<void>((done) => {
        const check = () => {
          const view = document.querySelector('[data-testid="diff-view"]');
          if (view?.getAttribute("data-path") === p && view.querySelector('[data-testid="diff-body"] .row.del')) done();
          else requestAnimationFrame(check);
        };
        check();
      });
      // The frame that paints it.
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      return performance.now() - t0;
    }, file);
    if (i > 0) times.push(ms);
    await expect(page.getByTestId("diff-body").locator(".row")).not.toHaveCount(0);
  }
  const rows = await page.getByTestId("diff-body").evaluate((el) => el.querySelectorAll(".row").length);
  const line = `diff 300 lines: click to painted, n=${times.length} p50=${pct(times, 50).toFixed(1)} p95=${pct(times, 95).toFixed(1)} max=${Math.max(...times).toFixed(1)} ms (rows drawn ${rows})`;
  console.log(line);
  info.annotations.push({ type: "perf", description: line });
  expect.soft(pct(times, 95)).toBeLessThanOrEqual(100);
});

test("a 50,000-line diff scrolls without dropped frames", async ({ gg }, info) => {
  test.setTimeout(240_000);
  const { page } = gg;
  const dir = makeRepo(
    "perf50k",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("big.ts", Array.from({ length: 25_000 }, (_, i) => `\tconst item${i} = compute(${i}, "a fairly ordinary line of code");`).join("\n") + "\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      write("big.ts", Array.from({ length: 25_000 }, (_, i) => `\tconst item${i} = compute(${i + 1}, "a fairly ordinary line of code");`).join("\n") + "\n");
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  const t0 = Date.now();
  await page.locator('[data-path="big.ts"] .path').click();
  await expect(page.getByTestId("diff-counts")).toHaveText("+25,000 −25,000", { timeout: 60_000 });
  await expect(page.getByTestId("diff-body").locator(".row.del").first()).toBeVisible();
  const loadMs = Date.now() - t0;
  const results: string[] = [`diff 50,000 lines: loaded in ${loadMs} ms (click to first lines)`];
  for (const wrap of [false, true]) {
    if (wrap) {
      await page.getByTestId("diff-wrap").click();
      await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
    }
    await page.waitForTimeout(500);
    const s = await page.getByTestId("diff-body").evaluate(async (el) => {
      const long: number[] = [];
      const obs = new PerformanceObserver((list) => list.getEntries().forEach((e) => long.push(e.duration)));
      try {
        obs.observe({ type: "longtask", buffered: false });
      } catch {
        // No long tasks in this browser.
      }
      el.scrollTop = 0;
      const deltas: number[] = [];
      const total = el.scrollHeight - el.clientHeight;
      const ms = 5000;
      await new Promise<void>((done) => {
        let start = 0;
        let last = 0;
        const step = (t: number) => {
          if (!start) start = last = t;
          else deltas.push(t - last);
          last = t;
          const f = Math.min(1, (t - start) / ms);
          el.scrollTop = f * total;
          if (f < 1) requestAnimationFrame(step);
          else done();
        };
        requestAnimationFrame(step);
      });
      obs.disconnect();
      const sorted = [...deltas].sort((a, b) => a - b);
      const at = (p: number) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
      return {
        frames: deltas.length,
        p50: at(0.5),
        p95: at(0.95),
        p99: at(0.99),
        max: sorted[sorted.length - 1],
        over25: deltas.filter((d) => d > 25).length,
        longTasks: long.length,
        rows: el.querySelectorAll(".row").length,
      };
    });
    results.push(
      `diff 50,000 lines scrolled (${wrap ? "wrapped" : "unwrapped"}): frames=${s.frames} p50=${s.p50.toFixed(1)} p95=${s.p95.toFixed(1)} p99=${s.p99.toFixed(1)} max=${s.max.toFixed(1)} ms, over 25 ms: ${s.over25}, long tasks: ${s.longTasks}, rows drawn ${s.rows}`,
    );
    expect.soft(s.p95, "p95 frame time, ms").toBeLessThanOrEqual(17.5);
  }
  for (const line of results) {
    console.log(line);
    info.annotations.push({ type: "perf", description: line });
  }
});
