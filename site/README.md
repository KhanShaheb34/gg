# gg.shakirul.com

The landing page for gg: plain HTML, CSS and a little JavaScript in `public/`, served by
Cloudflare Workers static assets (`wrangler.jsonc`), and one small Worker script,
`worker/index.ts`, that counts gg's update checks under `/update/` (below). No build step: the
one generated page, the changelog, is committed as it is served.

From this folder:

```sh
npx wrangler@4 dev       # preview on http://localhost:8787 (applies _headers and _redirects)
sh scripts/deploy.sh      # publish to gg.shakirul.com; checks the download is present and matches latest.json
```

## What lives where

- `worker/`: the counting of gg's update checks. gg (with **Share anonymous usage** on) sends `/update/<system>/<processor>/<version>?d=<0|1>&m=<0|1>` beside
  each update check (which asks GitHub alone). The script runs first for `/update/*` only (`run_worker_first`); everything else is
  the static files as before (a path no file matches comes to the script and is handed back to
  them, for the 404 page). A request whose every part is on the allowlist (`worker/check.ts`:
  system `darwin`, `linux` or `windows`; a known processor; an `X.Y.Z` version; exactly `d` and
  `m`, each 0 or 1) adds one to a row of counters in the D1 database `gg-usage` (binding
  `USAGE`, table `counts`, made by `migrations/0001_counts.sql`): the row of its UTC day,
  version, system, processor and country (`request.cf.country`, else `XX`), whose `checks`
  goes up by one, `daily_actives` by `d` and `monthly_actives` by `m`. There is no row per
  request and no time of day; nothing else of the request is read. The write runs after the
  answer (`waitUntil`) and its failures are ignored: every `/update/...` request, recorded or
  not, is answered 204 with no body at once; gg reads only the status, and never learns about
  updates from here, so releases change nothing here. Its tests run with the app's unit tests
  (`pnpm test`), on node's SQLite with the real migration applied.
- Reading the numbers, with the wrangler login you already have (`npx wrangler@4 login`), no
  API token:

  ```sh
  CLOUDFLARE_ACCOUNT_ID=<account id> node site/scripts/usage.mjs [daily|monthly|versions|systems|countries] [--days N] [--month YYYY-MM]
  ```

  It runs `wrangler d1 execute gg-usage --remote --json` (from `site/`) with the reports' SQL;
  `--sql` prints the queries instead, `--local` reads the local database of `wrangler dev`.
  Daily actives are the day's `d=1` checks, monthly actives the month's `m=1` checks. The
  counters are kept until deleted. On the Workers Free plan D1 takes 100,000 rows written a
  day (about one per counted check); past that, checks go uncounted that day and are still
  answered 204.
- Setting the database up (done once, already done for `gg-usage`): `npx wrangler@4 d1 create
  gg-usage`, its id in `wrangler.jsonc`, then `npx wrangler@4 d1 migrations apply gg-usage
  --remote` from `site/`, before the Worker that writes to it is deployed. A new migration
  goes in `migrations/` and is applied the same way.

- `public/latest.json`: the release shown on the page (`version`, `file`, `sizeMb`,
  `sha256`). A release script rewrites it; the HTML needs no change. The size and the SHA-256
  appear only when set. The page links `/download/<file>`; put the DMG at
  `public/download/<file>` before deploying. `index.html` carries the release too, as the
  fallback for visitors without JavaScript and for search engines: the elements marked
  `data-latest` (version, size, checksum) and `softwareVersion` and `fileSize` in its
  structured data (a comment in its `<head>` points at them).
- `changelog.md`: what changed in each release, newest first, shown at `/changelog`.
  `node site/scripts/changelog.mjs` (from the repository's root) makes `public/changelog.html` from it and dates the page's
  line in `public/sitemap.xml`; both are committed. To add a release, with each release of the
  app:

  1. At the top of `changelog.md`, add `## X.Y.Z (YYYY-MM-DD)` (the GitHub release's
     publication day, UTC) and under it the release notes' opening sentence and their "What
     changed" section, without the downloads, first-launch and Windows/Linux parts that every
     release repeats. GitHub links go through `/github/...`.
  2. Run `node site/scripts/changelog.mjs`, look at `/changelog` in `wrangler dev`, and commit
     `changelog.md`, `public/changelog.html` and `public/sitemap.xml` together.

  The script stops, naming the line, on anything the page cannot show or on releases out of
  order. `deploy.sh` runs it with `--check` first and refuses to publish
  when the page differs from `changelog.md`, or when the newest entry is not
  `public/latest.json`'s version (so a release cannot go out without its entry, and an
  unreleased version cannot be listed).
- `public/_redirects`: `/github` points at the source repository. Every GitHub link on the
  page goes through it, so a rename of the repository is a one-line change there.
- `public/_headers`: security headers (a strict CSP: no third-party anything) and caching.
- `public/img/`: the app's screenshots, each cropped into `<name>-<theme>-1x.webp` and
  `-2x.webp` (lossless) for `srcset`. One command, from the repository root, remakes them all:

  ```sh
  bash site/scripts/screens.sh   # capture at 1× and 2×, then crop; --no-capture to only crop
  node site/scripts/images.mjs   # then the social preview (public/og.png) and the icons
  ```

  The capture (`scripts/shots.mjs`, `scripts/shots.config.ts`) runs a copy of the app's own
  `e2e/screens.spec.ts` and `e2e/syntax-screens.spec.ts` at device scale 1 and 2 against gg-devserver and the Vite dev server,
  as the e2e tests do, and writes the shots to `.shots/` (git-ignored). It needs
  `pnpm install`, cargo (it builds gg-devserver into this checkout's `target/`; delete that
  folder afterwards, it is large), ImageMagick and cwebp, and port 1420 free (or another port in `GG_E2E_PORT`, as for the
  e2e tests).
- `public/video/`: the home page's demo, `demo-dark.mp4` and `demo-light.mp4` (1920×1200,
  H.264, looping, with sound that is off until the visitor turns it on) and their posters
  `demo-dark.webp` and `demo-light.webp`. `main.js` picks the file for the theme and swaps it
  when the theme changes, plays it muted while it is in view (not when the visitor prefers
  reduced motion: then it waits for its Play button), and gives it a pause and a sound button.
  Without JavaScript the browser's own controls show. The CSP allows same-origin media
  (`media-src 'self'`).
- `public/features.html`: everything gg does, at length; the home page keeps the short
  version and links to it. Its line in `public/sitemap.xml` is dated by hand, as the home
  page's is.
- Making the demo video: the files are 60 frames a second, about 34 s, under 8 MB each. One
  command, from the repository root, remakes them and their posters, for a later release or
  after the interface changes:

  ```sh
  bash site/scripts/demo/film.sh   # --no-capture: from the shots already taken; --finish: only sound and encode
  ```

  It is the real app throughout, filmed the way the screenshots are taken: `scripts/demo/capture.spec.ts`
  drives it with Playwright against gg-devserver through the story (the graph, a file's diff, a
  commit with an AI-written message, a branch's right-click menu, a pull request and its checks)
  in a made-up repository, "shop" (`scripts/demo/repo.ts`; every name in it is invented, `gh` and
  the AI tool are the tests' stand-ins, and nothing reaches the network), and keeps each state
  as a still at three device pixels per CSS pixel, with where everything is. `scripts/demo/film.html`
  then draws the film from those stills, a frame at a time: the window on the site's paper, the
  pointer, the camera, the captions and the two cards, in the site's own colours and type;
  `render.mjs` photographs each frame, and `finish.mjs` lays the sound, encodes, takes the
  posters and checks the files against what the page expects. `scripts/demo/timeline.mjs` holds
  what the capture and the film share; the story's timing and the captions are at the top of
  `film.html`'s script. The closing card shows the version in `package.json`.

  It needs what the screenshots need (`pnpm install`, cargo, port 1420 free or `GG_E2E_PORT`)
  and ffmpeg and cwebp; it writes its shots and masters to `site/.demo/` (git-ignored, a few
  hundred MB: delete it afterwards, and `target/`). To look at single frames before a whole
  render: `node site/scripts/demo/render.mjs dark --frame 150,640` (PNGs in `site/.demo/`).

  The sound (`scripts/demo/audio/`) was made once with ElevenLabs and is kept in the
  repository: `music.mp3` (Music v2.5, 35 s, instrumental: "Calm, minimal ambient electronic
  underscore…"), and `click.mp3`, `key.mp3` and `chime.mp3` (Sound Effects v3). `finish.mjs`
  places them on the film's cues, tunes the chime to the music's key, and brings the mix to
  −16 LUFS. If the story's length changes much, the music needs making again at the new length.
- `og/og.html`: the social preview, with the home page's headline and the 2× capture of the graph,
  drawn at twice its size and scaled to 1200×630. Change its words when the hero's change.
- `node site/scripts/preview.mjs [url]` (site served) screenshots the page at device scale 1
  and 2, 1920 to 375 px wide, both themes, into `.preview/` (git-ignored); prints overflow,
  bytes loaded, and for every image whether it has at least as many pixels as it is shown at.
