// Finishes the demo video from what render.mjs left in site/.demo/: lays the sound to the
// film's cues (cues.json), encodes site/public/video/demo-<theme>.mp4 from each master, takes
// the posters, and checks every file against what the page expects. Run through film.sh.
//   node site/scripts/demo/finish.mjs [dark,light]
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";

const here = import.meta.dirname;
const root = path.resolve(here, "..", "..", "..");
const work = path.join(root, "site", ".demo");
const out = path.join(root, "site", "public", "video");
const themes = (process.argv[2] ?? "dark,light").split(",");
const ffmpeg = process.env.FFMPEG ?? "ffmpeg";
const ffprobe = process.env.FFPROBE ?? "ffprobe";
const run = (cmd, args) => execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 26 });
/** Each file at most this many bytes (the page loads it on phones too). */
const LIMIT = 8_000_000;
const AUDIO_KBPS = 112;
/** The poster: the graph, a second after the window opens. */
const POSTER_AFTER_OPEN = 1.1;

mkdirSync(out, { recursive: true });
const cues = JSON.parse(readFileSync(path.join(work, "cues.json"), "utf8"));

// ---- the sound -------------------------------------------------------------------------
// A quiet music bed and soft sounds on what the pointer and the keys do, all made with
// ElevenLabs (audio/, see the README). The music is in D; the chime, made in C, is tuned up a
// tone to sit in its last chord, which the film's last beat (the checks pass) is laid on.
const audio = (name) => path.join(here, "audio", name);
const MUSIC_AT = cues.passing - 26.08; // the music's last chord lands as the checks pass
const sounds = [];
const lay = (file, at, filters) => sounds.push({ file, at, filters });
lay("music.mp3", Math.max(0, MUSIC_AT), `afade=t=in:d=0.5,volume=0.9`);
cues.keys.forEach((at, i) => lay("key.mp3", at, `atrim=0.045:0.135,asetpts=PTS-STARTPTS,afade=t=out:st=0.06:d=0.03,volume=${[0.5, 0.42, 0.36, 0.46][i % 4]}`));
lay("key.mp3", cues.enter, "atrim=0.13:0.3,asetpts=PTS-STARTPTS,afade=t=out:st=0.12:d=0.05,volume=0.55");
for (const at of cues.clicks) lay("click.mp3", at, "atrim=0.13:0.24,asetpts=PTS-STARTPTS,afade=t=out:st=0.07:d=0.04,volume=0.6");
lay("chime.mp3", cues.passing, "asetrate=44100*1.1123,aresample=44100,afade=t=out:st=0.9:d=0.4,volume=0.4");

function mix(gainDb, target) {
  const inputs = sounds.flatMap((s) => ["-i", audio(s.file)]);
  const chains = sounds.map((s, i) => `[${i}:a]aformat=sample_rates=44100:channel_layouts=stereo,${s.filters},adelay=${Math.round(s.at * 1000)}:all=1[s${i}]`);
  const end = cues.duration;
  const graph = `${chains.join(";")};${sounds.map((_, i) => `[s${i}]`).join("")}amix=inputs=${sounds.length}:normalize=0:duration=longest,` +
    `apad,atrim=0:${end},afade=t=out:st=${(end - 1.0).toFixed(3)}:d=0.95,volume=${gainDb}dB,alimiter=limit=0.84:level=false[out]`;
  return run(ffmpeg, ["-y", "-hide_banner", ...inputs, "-filter_complex", graph, "-map", "[out]", ...target]);
}
const wav = path.join(work, "sound.wav");
mix(0, ["-c:a", "pcm_s16le", wav]);
// ebur128 reports on stderr.
const measure = (file) =>
  Number(/I:\s+(-?[\d.]+) LUFS/.exec(execFileSync("sh", ["-c", `"${ffmpeg}" -hide_banner -nostats -i "${file}" -af ebur128 -f null - 2>&1 | tail -12`], { encoding: "utf8" }))[1]);
const before = measure(wav);
mix((-16 - before).toFixed(2), ["-c:a", "pcm_s16le", wav]);
console.log(`sound: ${before} LUFS as mixed, ${measure(wav)} LUFS after the gain`);

// ---- the films -------------------------------------------------------------------------
for (const theme of themes) {
  const master = path.join(work, `master-${theme}.mkv`);
  const mp4 = path.join(out, `demo-${theme}.mp4`);
  const seconds = cues.duration;
  // Two passes at the bitrate that fills the limit (less a little for the container), unless
  // constant quality already fits: flat interface colours rarely need the whole budget.
  const video = ["-vf", "scale=in_range=pc:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p",
    "-c:v", "libx264", "-profile:v", "high", "-preset", "veryslow", "-tune", "animation",
    "-x264-params", "keyint=300:min-keyint=30:aq-mode=3", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];
  const sound = ["-c:a", "aac", "-b:a", `${AUDIO_KBPS}k`, "-ac", "2", "-ar", "44100"];
  const encode = (rate) => run(ffmpeg, ["-y", "-hide_banner", "-loglevel", "error", "-i", master, "-i", wav, "-map", "0:v", "-map", "1:a", ...video, ...rate, ...sound, "-t", String(seconds), "-movflags", "+faststart", mp4]);
  encode(["-crf", process.env.GG_DEMO_CRF ?? "17"]);
  if (statSync(mp4).size > LIMIT) {
    const kbps = Math.floor((LIMIT * 0.955 * 8) / seconds / 1000 - AUDIO_KBPS);
    const log = path.join(work, `pass-${theme}`);
    run(ffmpeg, ["-y", "-hide_banner", "-loglevel", "error", "-i", master, ...video, "-b:v", `${kbps}k`, "-pass", "1", "-passlogfile", log, "-an", "-f", "null", "-"]);
    encode(["-b:v", `${kbps}k`, "-pass", "2", "-passlogfile", log]);
  }
  const webp = path.join(out, `demo-${theme}.webp`);
  const png = path.join(work, `poster-${theme}.png`);
  run(ffmpeg, ["-y", "-hide_banner", "-loglevel", "error", "-ss", String(cues.open + POSTER_AFTER_OPEN), "-i", master, "-frames:v", "1", png]);
  run("cwebp", ["-quiet", "-q", "86", "-m", "6", "-sharp_yuv", png, "-o", webp]);

  // What the page was promised.
  const probe = JSON.parse(run(ffprobe, ["-v", "error", "-show_streams", "-show_format", "-of", "json", mp4]));
  const v = probe.streams.find((s) => s.codec_type === "video");
  const a = probe.streams.find((s) => s.codec_type === "audio");
  const size = statSync(mp4).size;
  const faststart = readFileSync(mp4).subarray(0, 4096).includes("moov");
  const facts = `${v.width}x${v.height} ${v.codec_name} ${v.profile} ${v.pix_fmt} ${v.r_frame_rate} fps, ${Number(probe.format.duration).toFixed(2)} s, ${a?.codec_name} ${a?.channels} ch, ${(size / 1e6).toFixed(2)} MB${faststart ? ", faststart" : ""}; poster ${(statSync(webp).size / 1000).toFixed(0)} kB`;
  console.log(`${theme}: ${facts}`);
  const wrong = [];
  if (v.width !== 1920 || v.height !== 1200) wrong.push("not 1920x1200");
  if (v.codec_name !== "h264" || v.profile !== "High" || v.pix_fmt !== "yuv420p") wrong.push("not H.264 High yuv420p");
  if (a?.codec_name !== "aac" || a.channels !== 2) wrong.push("no stereo AAC");
  if (size > LIMIT) wrong.push("over 8 MB");
  if (!faststart) wrong.push("no faststart");
  if (Number(probe.format.duration) < 30 || Number(probe.format.duration) > 45) wrong.push("not 30 to 45 s");
  if (wrong.length) throw new Error(`${theme}: ${wrong.join(", ")}`);
}
