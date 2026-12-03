// Draws the film (film.html) a frame at a time in a headless browser and hands the frames to
// ffmpeg, which keeps them as a lossless RGB master, site/.demo/master-<theme>.mkv; writes
// what the sound is laid to as site/.demo/cues.json. Run through film.sh, after the capture.
//   node site/scripts/demo/render.mjs dark [--frame N]   (--frame: one frame as a PNG, to look at)
import { spawn } from "node:child_process";
import { createReadStream, existsSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import path from "node:path";
import { chromium } from "@playwright/test";
import { STAGE } from "./timeline.mjs";

const here = import.meta.dirname;
const root = path.resolve(here, "..", "..", "..");
const work = path.join(root, "site", ".demo");
const theme = process.argv[2] ?? "dark";
const only = process.argv.includes("--frame") ? process.argv[process.argv.indexOf("--frame") + 1].split(",").map(Number) : null;
const ffmpeg = process.env.FFMPEG ?? "ffmpeg";
const version = JSON.parse(readFileSync(path.join(root, "package.json"), "utf8")).version;

// This folder and the shots, on this computer only.
const types = { ".html": "text/html", ".mjs": "text/javascript", ".png": "image/png", ".json": "application/json" };
const server = http.createServer((req, res) => {
  const url = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = url.startsWith("/shots/") ? path.join(work, url) : path.join(here, url);
  if (!file.startsWith(work) && !file.startsWith(here)) return res.writeHead(403).end();
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
  createReadStream(file).pipe(res);
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch();
const page = await (await browser.newContext({ viewport: { width: STAGE.w, height: STAGE.h }, deviceScaleFactor: STAGE.dpr })).newPage();
page.on("pageerror", (e) => { console.error(String(e)); process.exit(1); });
await page.goto(`${origin}/film.html?theme=${theme}&version=${version}`);
await page.waitForFunction(() => window.film);
const { frames, fps, cues, times } = await page.evaluate(() => ({ frames: film.frames, fps: film.fps, cues: film.cues, times: film.times }));
writeFileSync(path.join(work, "cues.json"), JSON.stringify({ ...cues, times }, null, 2));

if (only) {
  for (const n of only) {
    await page.evaluate((i) => film.frame(i), n);
    await page.screenshot({ path: path.join(work, `frame-${theme}-${String(n).padStart(4, "0")}.png`) });
  }
} else {
  const out = path.join(work, `master-${theme}.mkv`);
  const enc = spawn(ffmpeg, ["-y", "-loglevel", "error", "-f", "image2pipe", "-framerate", String(fps), "-c:v", "png", "-i", "-",
    "-c:v", "libx264rgb", "-preset", "veryfast", "-qp", "0", "-pix_fmt", "rgb24", out], { stdio: ["pipe", "inherit", "inherit"] });
  const started = Date.now();
  let last = null;
  let png = null;
  for (let n = 0; n < frames; n++) {
    const key = await page.evaluate((i) => film.frame(i), n);
    if (key !== last) png = await page.screenshot({ type: "png" });
    last = key;
    if (!enc.stdin.write(png)) await new Promise((drained) => enc.stdin.once("drain", drained));
    if (n % 120 === 0) process.stdout.write(`\r${theme}: frame ${n} of ${frames}`);
  }
  enc.stdin.end();
  await new Promise((closed) => enc.on("close", closed));
  console.log(`\r${theme}: ${frames} frames (${(frames / fps).toFixed(2)} s) in ${Math.round((Date.now() - started) / 1000)} s -> ${path.relative(root, out)}`);
}
await browser.close();
server.close();
