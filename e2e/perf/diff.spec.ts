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
  if (process.env.GG_PERF_SYNTAX_OFF) {
    // The same run with syntax colours off (to compare with them on).
    await page.evaluate(async () => {
      const url = (window as unknown as { __GG_DEV_URL__: string }).__GG_DEV_URL__;
      await fetch(`${url}/invoke`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cmd: "update_settings", args: { patch: { diffSyntax: false } } }) });
    });
    await page.reload();
  }
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="a.ts"]')).toBeVisible();
  const times: number[] = [];
  const firstFrames: number[] = [];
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
      // The frame its lines are in (they are painted at its end), then the next one.
      const inFrame = performance.now() - t0;
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      return [performance.now() - t0, inFrame];
    }, file);
    if (i > 0) {
      times.push(ms[0]);
      firstFrames.push(ms[1]);
    }
    await expect(page.getByTestId("diff-body").locator(".row")).not.toHaveCount(0);
  }
  const rows = await page.getByTestId("diff-body").evaluate((el) => el.querySelectorAll(".row").length);
  const line = `diff 300 lines: click to painted, n=${times.length} p50=${pct(times, 50).toFixed(1)} p95=${pct(times, 95).toFixed(1)} max=${Math.max(...times).toFixed(1)} ms; in the frame that paints them p50=${pct(firstFrames, 50).toFixed(1)} p95=${pct(firstFrames, 95).toFixed(1)} (rows drawn ${rows})`;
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

/** A TypeScript module of about `n` lines (functions, comments, strings, an object), its text varied by `seed`. */
function tsModule(n: number, seed: number): string[] {
  const out: string[] = [`// Module ${seed}: prices, carts and the totals of them.`, `import { round } from "./round";`, ""];
  for (let f = 0; out.length < n; f++) {
    out.push(
      `/** The total of cart ${f} (seed ${seed}), in cents. */`,
      `export function total${f}(items: { cents: number; count: number }[], rate = 0.${(f % 9) + 1}): number {`,
      `  let sum = 0; // running total`,
      `  for (const item of items) {`,
      `    sum += item.cents * item.count;`,
      `  }`,
      `  const label = "cart ${f} of module ${seed}";`,
      `  return round(sum * (1 + rate), label.length);`,
      `}`,
      "",
    );
  }
  return out.slice(0, n);
}

test("a 300-line diff of a 1,000-line TypeScript file is coloured within 150 ms of the click", async ({ gg }, info) => {
  test.setTimeout(180_000);
  const { page } = gg;
  const COUNT = 21;
  const dir = makeRepo(
    "perfsyntax",
    (git, write) => {
      git("init", "-q", "-b", "main");
      for (let i = 0; i < COUNT; i++) write(`m${String(i).padStart(2, "0")}.ts`, tsModule(1000, i).join("\n") + "\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      // 150 lines changed in each (every other line that has `sum`): 150 removed, 150 added,
      // with their context.
      for (let i = 0; i < COUNT; i++) {
        const lines = tsModule(1000, i);
        const withSum = lines.flatMap((l, at) => (l.includes("sum") ? [at] : []));
        for (const at of withSum.filter((_, k) => k % 2 === 0).slice(0, 150)) lines[at] = lines[at].replace("sum", "total");
        write(`m${String(i).padStart(2, "0")}.ts`, lines.join("\n") + "\n");
      }
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="m00.ts"]')).toBeVisible();
  page.on("console", (m) => {
    if (m.text().includes(" painted ")) console.log(m.text());
  });
  // When each request to the core goes and comes back (to tell the core's time from the page's).
  await page.evaluate(() => {
    const w = window as unknown as { __times: { cmd: string; start: number; end: number }[] };
    w.__times = [];
    const real = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const cmd = typeof init?.body === "string" ? (JSON.parse(init.body).cmd as string) : "";
      const start = performance.now();
      const r = await real(input, init);
      if (cmd === "file_diff" || cmd === "diff_syntax") w.__times.push({ cmd, start, end: performance.now() });
      return r;
    };
  });
  const painted: number[] = [];
  const coloured: number[] = [];
  let drawnRows = 0;
  for (let i = 0; i < COUNT; i++) {
    // Each file once: nothing of it was coloured before.
    const file = `m${String(i).padStart(2, "0")}.ts`;
    const [p, c] = await page.evaluate(async (f) => {
      const row = document.querySelector<HTMLElement>(`[data-testid="commit-files"] [data-path="${f}"] .path`)!;
      const t0 = performance.now();
      row.click();
      const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));
      const until = async (ok: () => boolean) => {
        while (!ok()) await frame();
        await frame();
        return performance.now() - t0;
      };
      const view = () => document.querySelector('[data-testid="diff-view"]');
      const p = await until(() => view()?.getAttribute("data-path") === f && !!view()?.querySelector('[data-testid="diff-body"] .row.del'));
      const c = await until(() => !!view()?.querySelector('[data-testid="diff-body"] [class*="syn-"]'));
      const times = (window as unknown as { __times: { cmd: string; start: number; end: number }[] }).__times.splice(0).map((x) => `${x.cmd} ${(x.start - t0).toFixed(0)}..${(x.end - t0).toFixed(0)}`);
      console.log(`${f}: painted ${p.toFixed(0)} coloured ${c.toFixed(0)}: ${times.join(", ")}`);
      return [p, c];
    }, file);
    if (i > 0) {
      painted.push(p);
      coloured.push(c);
    }
    drawnRows = await page.getByTestId("diff-body").evaluate((el) => el.querySelectorAll(".row").length);
  }
  const lines = [
    `syntax 300-line diff of a 1,000-line TS file, click to plain painted: n=${painted.length} p50=${pct(painted, 50).toFixed(1)} p95=${pct(painted, 95).toFixed(1)} max=${Math.max(...painted).toFixed(1)} ms`,
    `syntax 300-line diff of a 1,000-line TS file, click to coloured: n=${coloured.length} p50=${pct(coloured, 50).toFixed(1)} p95=${pct(coloured, 95).toFixed(1)} max=${Math.max(...coloured).toFixed(1)} ms (rows drawn ${drawnRows})`,
  ];
  for (const line of lines) {
    console.log(line);
    info.annotations.push({ type: "perf", description: line });
  }
  expect.soft(pct(painted, 95)).toBeLessThanOrEqual(100);
  expect.soft(pct(coloured, 95)).toBeLessThanOrEqual(150);

  // Holding ]: 15 files in quick steps, then the last one's colours come as fast as one
  // file's do (no work queued behind it).
  await page.locator('[data-path="m00.ts"] .path').click();
  await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible();
  const held = await page.evaluate(async () => {
    const press = () => window.dispatchEvent(new KeyboardEvent("keydown", { key: "]", bubbles: true, cancelable: true }));
    for (let k = 0; k < 15; k++) {
      press();
      await new Promise((r) => setTimeout(r, 33)); // a held key's repeat
    }
    const t0 = performance.now();
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));
    for (;;) {
      const v = document.querySelector('[data-testid="diff-view"]');
      if (v?.getAttribute("data-path") === "m15.ts" && v.querySelector('[data-testid="diff-body"] [class*="syn-"]')) break;
      await frame();
    }
    await frame();
    return performance.now() - t0;
  });
  const line = `syntax holding ] over 15 files (33 ms apart): last key to the last file coloured ${held.toFixed(1)} ms`;
  console.log(line);
  info.annotations.push({ type: "perf", description: line });
  expect.soft(held).toBeLessThanOrEqual(150);
});

test("the largest coloured diff scrolls without dropped frames", async ({ gg }, info) => {
  test.setTimeout(240_000);
  const { page } = gg;
  const N = 3000;
  const dir = makeRepo(
    "perfsyntaxbig",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("big.ts", tsModule(N, 1).join("\n") + "\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      // Every line that is not blank changed.
      write("big.ts", tsModule(N, 1).map((l) => (l ? ` ${l}` : l)).join("\n") + "\n");
    },
    path.join(gg.home, "more"),
  );
  await page.goto("/");
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  const t0 = Date.now();
  await page.locator('[data-path="big.ts"] .path').click();
  await expect(page.getByTestId("diff-body").locator(".row.del").first()).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible({ timeout: 10_000 });
  const counts = await page.getByTestId("diff-counts").textContent();
  const results = [`syntax ${N}-line file, every line but the blank ones changed (${counts}): coloured ${Date.now() - t0} ms after the click`];
  for (const wrap of [false, true]) {
    if (wrap) {
      await page.getByTestId("diff-wrap").click();
      await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
    }
    await page.waitForTimeout(500);
    const s = await page.getByTestId("diff-body").evaluate(async (el) => {
      el.scrollTop = 0;
      const deltas: number[] = [];
      const total = el.scrollHeight - el.clientHeight;
      await new Promise<void>((done) => {
        let start = 0;
        let last = 0;
        const step = (t: number) => {
          if (!start) start = last = t;
          else deltas.push(t - last);
          last = t;
          const f = Math.min(1, (t - start) / 5000);
          el.scrollTop = f * total;
          if (f < 1) requestAnimationFrame(step);
          else done();
        };
        requestAnimationFrame(step);
      });
      const sorted = [...deltas].sort((a, b) => a - b);
      const at = (p: number) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
      return { frames: deltas.length, p50: at(0.5), p95: at(0.95), max: sorted[sorted.length - 1], over25: deltas.filter((d) => d > 25).length, spans: el.querySelectorAll("[class*='syn-']").length };
    });
    results.push(
      `syntax coloured diff (${counts}) scrolled (${wrap ? "wrapped" : "unwrapped"}): frames=${s.frames} p50=${s.p50.toFixed(1)} p95=${s.p95.toFixed(1)} max=${s.max.toFixed(1)} ms, over 25 ms: ${s.over25}, coloured pieces drawn ${s.spans}`,
    );
    expect.soft(s.over25, "frames over 25 ms").toBe(0);
  }
  for (const line of results) {
    console.log(line);
    info.annotations.push({ type: "perf", description: line });
  }
});
