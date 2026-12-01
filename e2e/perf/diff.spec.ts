// The diff view's budgets, in Chromium against the e2e harness's gg-devserver (a release build
// of the core with GG_PERF=1). Runs only with GG_PERF=1 (see playwright.config.ts); with
// GG_PERF_SYNTAX_OFF=1 the syntax colours' tests run with the colours off, to compare:
//
//   GG_PERF=1 pnpm e2e e2e/perf/diff
//
// 1. A 300-line diff shows within 100 ms of the click: from the click (in the page, by
//    performance.now) to the frame after its lines are in the page, twenty times, opening two
//    files of the Commit tab in turn (each a read by the core and git).
// 2. A 50,000-line diff scrolls without dropped frames: once loaded, it is scrolled top to
//    bottom over 5 s (unwrapped, then wrapped) while every requestAnimationFrame delta is
//    recorded; the main thread's long tasks (over 50 ms) are counted too.
// 3. Syntax colours: an ordinary diff and a 300-line diff of a 1,000-line TypeScript file,
//    from the click to the frame that shows their lines and to the one that shows colours (the
//    first file of the language, cold, apart); holding ] (every frame, the last file's
//    colours); a file coloured ahead (hovered, ] after a rest); a large coloured diff scrolled.
// This measures Chromium, not the WKWebView the macOS app ships with.
import path from "node:path";
import type { Page, TestInfo } from "@playwright/test";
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

/** Turns the syntax colours off for this run (GG_PERF_SYNTAX_OFF=1), to compare with them on. */
async function syntaxOffMaybe(page: Page): Promise<boolean> {
  // Written and the page loaded again either way, so the two runs start alike.
  const off = !!process.env.GG_PERF_SYNTAX_OFF;
  await page.evaluate(async (on) => {
    const url = (window as unknown as { __GG_DEV_URL__: string }).__GG_DEV_URL__;
    await fetch(`${url}/invoke`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cmd: "update_settings", args: { patch: { diffSyntax: on } } }) });
  }, !off);
  await page.reload();
  return off;
}

/** `count` TypeScript modules of `size` lines, `changed` lines changed in each (lines that have `sum`, spread). */
function tsRepo(name: string, count: number, size: number, changed: number, parent: string): string {
  return makeRepo(
    name,
    (git, write) => {
      git("init", "-q", "-b", "main");
      for (let i = 0; i < count; i++) write(`m${String(i).padStart(2, "0")}.ts`, tsModule(size, i).join("\n") + "\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Start");
      for (let i = 0; i < count; i++) {
        const lines = tsModule(size, i);
        const withSum = lines.flatMap((l, at) => (l.includes("sum") ? [at] : []));
        const step = Math.max(1, Math.floor(withSum.length / changed));
        for (const at of withSum.filter((_, k) => k % step === 0).slice(0, changed)) lines[at] = lines[at].replace("sum", "total");
        write(`m${String(i).padStart(2, "0")}.ts`, lines.join("\n") + "\n");
      }
    },
    parent,
  );
}

/**
 * Clicks each of `count` files of the Commit tab once (none of them coloured before): from the
 * click to the frame that paints its lines, and (colours on) to the frame that paints its
 * first coloured piece. The first click is the first file of the language this run: cold.
 */
async function clickThrough(page: Page, count: number, colours: boolean) {
  if (process.env.GG_PERF_TRACE) {
    page.on("console", (m) => m.text().startsWith("T ") && console.log(m.text()));
    await page.evaluate(() => {
      const real = window.fetch.bind(window);
      window.fetch = async (input, init) => {
        const cmd = typeof init?.body === "string" ? (JSON.parse(init.body).cmd as string) : "";
        const start = performance.now();
        const r = await real(input, init);
        if (cmd === "file_diff" || cmd === "diff_syntax") console.log(`T ${cmd} ${start.toFixed(0)}..${performance.now().toFixed(0)}`);
        return r;
      };
    });
  }
  const painted: number[] = [];
  const coloured: number[] = [];
  for (let i = 0; i < count; i++) {
    const file = `m${String(i).padStart(2, "0")}.ts`;
    const [p, c] = await page.evaluate(
      async ([f, on]) => {
        const row = document.querySelector<HTMLElement>(`[data-testid="commit-files"] [data-path="${f}"] .path`)!;
        const t0 = performance.now();
        console.log(`T click ${t0.toFixed(0)}`);
        row.click();
        const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));
        const until = async (ok: () => boolean) => {
          while (!ok()) await frame();
          await frame();
          return performance.now() - t0;
        };
        const view = () => document.querySelector('[data-testid="diff-view"]');
        const p = await until(() => view()?.getAttribute("data-path") === f && !!view()?.querySelector('[data-testid="diff-body"] .row.del'));
        const c = on ? await until(() => !!view()?.querySelector('[data-testid="diff-body"] [class*="syn-"]')) : 0;
        console.log(`T painted ${(t0 + p).toFixed(0)} coloured ${(t0 + c).toFixed(0)}`);
        return [p, c];
      },
      [file, colours] as const,
    );
    painted.push(p);
    coloured.push(c);
    if (process.env.GG_PERF_PAUSE) await page.waitForTimeout(Number(process.env.GG_PERF_PAUSE));
  }
  return { painted, coloured };
}

function report(info: TestInfo, lines: string[]) {
  for (const line of lines) {
    console.log(line);
    info.annotations.push({ type: "perf", description: line });
  }
}

const stats = (xs: number[]) => `p50=${pct(xs, 50).toFixed(1)} p95=${pct(xs, 95).toFixed(1)} max=${Math.max(...xs).toFixed(1)} ms`;

test("an ordinary diff (200-line file, 10 lines changed) is coloured close to its plain paint", async ({ gg }, info) => {
  test.setTimeout(180_000);
  const { page } = gg;
  const dir = tsRepo("perfsmall", 21, 200, 10, path.join(gg.home, "more"));
  await page.goto("/");
  const off = await syntaxOffMaybe(page);
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="m00.ts"]')).toBeVisible();
  const { painted, coloured } = await clickThrough(page, 21, !off);
  const lines = [`syntax ordinary diff${off ? " (colours off)" : ""}, click to plain painted: ${stats(painted.slice(1))}; cold first file ${painted[0].toFixed(1)} ms`];
  if (!off) lines.push(`syntax ordinary diff, click to coloured: ${stats(coloured.slice(1))}; cold first file of the language ${coloured[0].toFixed(1)} ms`);
  report(info, lines);
  expect.soft(pct(painted.slice(1), 95)).toBeLessThanOrEqual(100);
  // Close to the plain paint: within two frames of it.
  if (!off) expect.soft(pct(coloured.slice(1), 95)).toBeLessThanOrEqual(120);
});

test("a 300-line diff of a 1,000-line TypeScript file is coloured within 150 ms of the click", async ({ gg }, info) => {
  test.setTimeout(180_000);
  const { page } = gg;
  const dir = tsRepo("perfsyntax", 21, 1000, 150, path.join(gg.home, "more"));
  await page.goto("/");
  const off = await syntaxOffMaybe(page);
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="m00.ts"]')).toBeVisible();
  const { painted, coloured } = await clickThrough(page, 21, !off);
  const drawnRows = await page.getByTestId("diff-body").evaluate((el) => el.querySelectorAll(".row").length);
  const lines = [`syntax 300-line diff of a 1,000-line TS file${off ? " (colours off)" : ""}, click to plain painted: ${stats(painted.slice(1))}; cold first file ${painted[0].toFixed(1)} ms`];
  if (!off) lines.push(`syntax 300-line diff of a 1,000-line TS file, click to coloured: ${stats(coloured.slice(1))}; cold first file of the language ${coloured[0].toFixed(1)} ms (rows drawn ${drawnRows})`);
  report(info, lines);
  expect.soft(pct(painted.slice(1), 95)).toBeLessThanOrEqual(100);
  if (!off) expect.soft(pct(coloured.slice(1), 95)).toBeLessThanOrEqual(150);
});

test("holding ] loses no frame, and the last file is coloured as fast as one", async ({ gg }, info) => {
  test.setTimeout(180_000);
  const { page } = gg;
  const dir = tsRepo("perfheld", 21, 1000, 150, path.join(gg.home, "more"));
  await page.goto("/");
  const off = await syntaxOffMaybe(page);
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await page.locator('[data-path="m00.ts"] .path').click();
  await expect(page.getByTestId("diff-body").locator(".row.del").first()).toBeVisible();
  if (!off) await expect(page.getByTestId("diff-body").locator("[class*='syn-']").first()).toBeVisible();
  await page.waitForTimeout(500);
  // 15 files, a held key's repeat apart, none of them coloured before; every frame's time from
  // the first press to the last file's colours (its lines, colours off).
  const r = await page.evaluate(async (on) => {
    const deltas: number[] = [];
    let last = performance.now();
    let going = true;
    const tick = (t: number) => {
      deltas.push(t - last);
      last = t;
      if (going) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    const press = () => window.dispatchEvent(new KeyboardEvent("keydown", { key: "]", bubbles: true, cancelable: true }));
    let t0 = 0;
    for (let k = 0; k < 15; k++) {
      // From the last key itself.
      if (k === 14) t0 = performance.now();
      press();
      await new Promise((res) => setTimeout(res, 33));
    }
    const frame = () => new Promise((res) => requestAnimationFrame(() => res(null)));
    for (;;) {
      const v = document.querySelector('[data-testid="diff-view"]');
      const sel = on ? '[data-testid="diff-body"] [class*="syn-"]' : '[data-testid="diff-body"] .row.del';
      if (v?.getAttribute("data-path") === "m15.ts" && v.querySelector(sel)) break;
      await frame();
    }
    await frame();
    going = false;
    const done = performance.now() - t0;
    const steady = deltas.slice(1);
    return { done, frames: steady.length, over25: steady.filter((d) => d > 25).length, max: Math.max(...steady) };
  }, !off);
  report(info, [
    `syntax holding ] over 15 files (33 ms apart)${off ? " (colours off)" : ""}: frames=${r.frames} over 25 ms: ${r.over25} max=${r.max.toFixed(1)} ms; last key to the last file ${off ? "painted" : "coloured"} ${r.done.toFixed(1)} ms`,
  ]);
  expect.soft(r.over25, "frames over 25 ms").toBe(0);
  expect.soft(r.done).toBeLessThanOrEqual(150);
});

test("a file rested on is coloured ahead: hovered before the click, or the next one after a rest", async ({ gg }, info) => {
  test.setTimeout(180_000);
  const { page } = gg;
  const dir = tsRepo("perfahead", 6, 1000, 150, path.join(gg.home, "more"));
  await page.goto("/");
  await syntaxOffMaybe(page);
  await open(page, dir);
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.locator('[data-path="m00.ts"]')).toBeVisible();
  // The first file of the language this run, hovered a moment before the click.
  await page.locator('[data-testid="commit-files"] [data-path="m00.ts"] .path').hover();
  await page.waitForTimeout(400);
  const timed = (sel: string) =>
    page.evaluate(async (s) => {
      const t0 = performance.now();
      const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));
      for (;;) {
        if (document.querySelector(s)) break;
        await frame();
      }
      await frame();
      return performance.now() - t0;
    }, sel);
  const clickAndTime = async (file: string) => {
    const t = timed(`[data-testid="diff-view"][data-path="${file}"] [data-testid="diff-body"] [class*="syn-"]`);
    await page.locator(`[data-testid="commit-files"] [data-path="${file}"] .path`).click();
    return t;
  };
  const hovered = await clickAndTime("m00.ts");
  // Rested on it: then ] to the next.
  await page.waitForTimeout(800);
  const t = timed('[data-testid="diff-view"][data-path="m01.ts"] [data-testid="diff-body"] [class*="syn-"]');
  await page.evaluate(() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "]", bubbles: true, cancelable: true })));
  const next = await t;
  report(info, [`syntax coloured ahead: the cold first file hovered 400 ms before its click ${hovered.toFixed(1)} ms; ] after resting on a file ${next.toFixed(1)} ms (click or key to coloured)`]);
  expect.soft(hovered).toBeLessThanOrEqual(150);
  expect.soft(next).toBeLessThanOrEqual(120);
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
