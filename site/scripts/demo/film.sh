#!/usr/bin/env bash
# The demo video, in one command: films the app in the fixture repository (capture.spec.ts,
# Playwright + gg-devserver, as the screenshots are taken), draws the film from those shots
# (render.mjs, film.html), then lays the sound and encodes it (finish.mjs) into
# site/public/video/demo-{dark,light}.mp4 and their posters. Needs pnpm install, cargo, ffmpeg
# and cwebp. Everything in between goes to site/.demo/ (git-ignored, a few hundred MB:
# delete it afterwards).
#   bash site/scripts/demo/film.sh               # everything, both themes
#   bash site/scripts/demo/film.sh --no-capture  # draw and encode from the shots already there
#   bash site/scripts/demo/film.sh --finish      # only the sound and the encode, from the masters
#   GG_DEMO_THEME=dark bash site/scripts/demo/film.sh   # one theme
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
work="$root/site/.demo"
themes="${GG_DEMO_THEME:-dark,light}"
mkdir -p "$work/tmp"
cd "$root"

if [[ "${1:-}" != "--no-capture" && "${1:-}" != "--finish" ]]; then
  # The fixtures' temp folders stay inside this checkout; cargo builds into its own target/.
  TMPDIR="$work/tmp" GG_DEMO_THEME="$themes" CARGO_TARGET_DIR="$root/target" CARGO_INCREMENTAL=0 \
    pnpm exec playwright test -c site/scripts/demo/capture.config.ts
fi
if [[ "${1:-}" != "--finish" ]]; then
  for theme in ${themes//,/ }; do
    node site/scripts/demo/render.mjs "$theme"
  done
fi
node site/scripts/demo/finish.mjs "$themes"
