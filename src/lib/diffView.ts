// The diff view's pure rules: a file's diff (parsed by the core) laid out as rows, the changed
// part of a removed line and the line that replaced it, how wide and how tall a line is in the
// monospace font, what is copied, where the next hunk is, and what each state says.

import type { DiffHunk, DiffLine, FileDiff } from "./types";

/** One row of the view: a hunk's header, or a line of it (`li`: its place among the diff's lines, hunk by hunk, as the syntax colours number them). */
export type DiffRow = { kind: "hunk"; hunk: DiffHunk; at: number } | { kind: "line"; line: DiffLine; li: number };

/** A file's rows, and what their layout needs to know of them. */
export type DiffRows = {
  rows: DiffRow[];
  /** The index of each hunk's header row. */
  hunks: number[];
  /** Digits of the widest line number on each side (at least 1). */
  oldDigits: number;
  newDigits: number;
  /** Columns of the widest line (tabs to their stops). */
  maxCols: number;
  /** Changed lines end in CR LF and others do not: the CR is shown where it is. */
  crMixed: boolean;
};

/** Columns a tab advances to (the next multiple of). */
export const TAB = 4;

/** `diff`'s rows: each hunk's header, then its lines. Empty for a diff without lines. */
export function rowsOf(diff: FileDiff | null): DiffRows {
  const rows: DiffRow[] = [];
  const hunks: number[] = [];
  let maxOld = 0;
  let maxNew = 0;
  let maxCols = 0;
  let cr = false;
  let lf = false;
  let li = 0;
  if (diff?.body.kind === "text") {
    diff.body.hunks.forEach((hunk, at) => {
      hunks.push(rows.length);
      rows.push({ kind: "hunk", hunk, at });
      maxOld = Math.max(maxOld, hunk.oldStart + hunk.oldLines);
      maxNew = Math.max(maxNew, hunk.newStart + hunk.newLines);
      for (const line of hunk.lines) {
        rows.push({ kind: "line", line, li: li++ });
        // Wide enough for every line: a line is counted only when it could be the widest (a
        // character takes at most TAB columns).
        if (line.text.length * TAB > maxCols) maxCols = Math.max(maxCols, columns(line.text));
        if (line.kind === "add" || line.kind === "del") {
          if (line.cr) cr = true;
          else lf = true;
        }
      }
    });
  }
  return {
    rows,
    hunks,
    oldDigits: String(Math.max(1, maxOld)).length,
    newDigits: String(Math.max(1, maxNew)).length,
    maxCols,
    crMixed: cr && lf,
  };
}

/** Whether `code` is drawn two columns wide (CJK, Hangul, full-width forms, most emoji). */
function wide(code: number): boolean {
  return (
    (code >= 0x1100 && code <= 0x115f) ||
    (code >= 0x2e80 && code <= 0xa4cf) ||
    (code >= 0xac00 && code <= 0xd7a3) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xfe30 && code <= 0xfe4f) ||
    (code >= 0xff00 && code <= 0xff60) ||
    (code >= 0xffe0 && code <= 0xffe6) ||
    (code >= 0x1f300 && code <= 0x1faff) ||
    (code >= 0x20000 && code <= 0x3fffd)
  );
}

/** How many monospace columns `text` takes: tabs to the next multiple of TAB, wide characters two. */
export function columns(text: string): number {
  let col = 0;
  for (const ch of text) {
    if (ch === "\t") col += TAB - (col % TAB);
    else col += wide(ch.codePointAt(0) ?? 0) ? 2 : 1;
  }
  return col;
}

/** How many lines `text` takes wrapped at `perLine` columns (at least one). */
export function wrappedLines(text: string, perLine: number): number {
  if (perLine <= 0) return 1;
  return Math.max(1, Math.ceil(columns(text) / perLine));
}

/** Longest line whose changed part is looked for: past it, none is marked. */
const INTRA_MAX = 2000;

/**
 * The changed part of `del` replaced by `add`: where it starts (the same in both) and where it
 * ends in each, by their common start and end; null when the lines are not alike enough for
 * the mark to help (less than half of the longer one in common), when nothing differs, or when
 * either is too long. Never splits a surrogate pair.
 */
export function changedPart(del: string, add: string): { start: number; delEnd: number; addEnd: number } | null {
  if (del === add || del.length > INTRA_MAX || add.length > INTRA_MAX) return null;
  const min = Math.min(del.length, add.length);
  let start = 0;
  while (start < min && del.charCodeAt(start) === add.charCodeAt(start)) start++;
  let end = 0;
  while (end < min - start && del.charCodeAt(del.length - 1 - end) === add.charCodeAt(add.length - 1 - end)) end++;
  // Whole characters only: a cut inside a surrogate pair moves outward.
  if (start > 0 && isLow(del.charCodeAt(start))) start--;
  if (end > 0 && isLow(del.charCodeAt(del.length - end))) end--;
  const same = start + end;
  if (same * 2 < Math.max(del.length, add.length)) return null;
  return { start, delEnd: del.length - end, addEnd: add.length - end };
}

const isLow = (c: number) => c >= 0xdc00 && c <= 0xdfff;

/**
 * Pairs each removed line with the line that replaced it: in each run of removed lines
 * followed by added ones, the first removed with the first added and so on. A map both ways
 * from row index to the other row's.
 */
export function pairsOf(rows: DiffRow[]): Map<number, number> {
  const out = new Map<number, number>();
  let i = 0;
  while (i < rows.length) {
    const r = rows[i];
    if (r.kind !== "line" || r.line.kind !== "del") {
      i++;
      continue;
    }
    const dels: number[] = [];
    while (i < rows.length && rows[i].kind === "line" && (rows[i] as { line: DiffLine }).line.kind === "del") dels.push(i++);
    const adds: number[] = [];
    while (i < rows.length && rows[i].kind === "line" && (rows[i] as { line: DiffLine }).line.kind === "add") adds.push(i++);
    for (let k = 0; k < Math.min(dels.length, adds.length); k++) {
      out.set(dels[k], adds[k]);
      out.set(adds[k], dels[k]);
    }
  }
  return out;
}

/** Where `text`'s trailing whitespace starts (its length when it has none). */
export function trailingSpaceAt(text: string): number {
  let i = text.length;
  while (i > 0 && (text[i - 1] === " " || text[i - 1] === "\t")) i--;
  return i;
}

/**
 * The text of rows `from`..`to` (inclusive, in either order) as copied: each line's own text,
 * no numbers, no `+`/`-`, no hunk headers or notes; the first from `fromOffset`, the last up to
 * `toOffset` (null: whole).
 */
export function copiedText(rows: DiffRow[], from: number, fromOffset: number, to: number, toOffset: number | null): string {
  if (from > to) {
    [from, to, fromOffset, toOffset] = [to, from, toOffset ?? 0, fromOffset];
  }
  const out: string[] = [];
  for (let i = from; i <= to; i++) {
    const r = rows[i];
    if (!r || r.kind !== "line" || r.line.kind === "note") continue;
    let text = r.line.text;
    if (i === to && toOffset !== null) text = text.slice(0, toOffset);
    if (i === from) text = text.slice(Math.min(fromOffset, text.length));
    out.push(text);
  }
  return out.join("\n");
}

/**
 * The hunk to go to from the view's top row `top`: the next one below it (`delta` 1), or the
 * one before (`delta` -1: the one starting above it, else the one before that when it starts
 * right there). Null when there is none.
 */
export function hunkFrom(hunks: number[], top: number, delta: 1 | -1): number | null {
  if (delta === 1) return hunks.find((h) => h > top) ?? null;
  for (let k = hunks.length - 1; k >= 0; k--) if (hunks[k] < top) return hunks[k];
  return null;
}

/** `bytes` as people read a size: "812 bytes", "48 KB", "2.4 MB". */
export function sizeWords(bytes: number): string {
  if (bytes < 1024) return `${bytes} byte${bytes === 1 ? "" : "s"}`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
  return `${(mb / 1024).toFixed(1)} GB`;
}

const MODE_NAMES: Record<string, string> = {
  "100644": "a file",
  "100755": "an executable file",
  "120000": "a symbolic link",
  "160000": "a submodule",
};

/** What a diff without changed lines says (a rename, a mode, an empty file). */
export function noTextWords(diff: FileDiff): string {
  const modeChanged = diff.oldMode !== null && diff.newMode !== null && diff.oldMode !== diff.newMode;
  const mode = modeChanged
    ? diff.oldMode === "100644" && diff.newMode === "100755"
      ? "it became executable"
      : diff.oldMode === "100755" && diff.newMode === "100644"
        ? "it is no longer executable"
        : `it changed from ${MODE_NAMES[diff.oldMode!] ?? diff.oldMode} to ${MODE_NAMES[diff.newMode!] ?? diff.newMode}`
    : null;
  switch (diff.status) {
    case "R":
      return mode ? `Renamed, and ${mode}; no line changed.` : "Renamed; no line changed.";
    case "C":
      return "Copied; no line changed.";
    case "A":
    case "?":
      return "An empty file.";
    case "D":
      return "An empty file, deleted.";
    default:
      return mode ? `No line changed: ${mode} (mode ${diff.oldMode} to ${diff.newMode}).` : "No line changed.";
  }
}

/** A submodule's change in words: its commits shortened. */
export function submoduleWords(old: string | null, now: string | null): string {
  const short = (c: string) => c.replace(/^([0-9a-f]{7})[0-9a-f]*/i, "$1");
  if (old === null && now === null) return "Another repository inside this one: its changes are its own.";
  if (old === null) return `Submodule added at ${short(now!)}.`;
  if (now === null) return `Submodule removed (it was at ${short(old)}).`;
  return `Submodule moved from ${short(old)} to ${short(now)}.`;
}

/**
 * The token classes of syntax colouring, by their letter on the wire (`a` the first): each a
 * CSS class (`syn-<name>`) coloured in `app.css`, in both themes. "plain" has no class.
 */
export const SYNTAX_CLASSES = [
  "plain",
  "comment",
  "string",
  "keyword",
  "number",
  "type",
  "function",
  "constant",
  "punct",
  "tag",
  "attr",
  "property",
  "escape",
  "regex",
  "heading",
  "markup",
] as const;

/** A piece of a line coloured as one class (its length in UTF-16 code units, as the line's string counts). */
export type Token = { len: number; cls: number };

/**
 * A line's tokens from the core (`c14a1d5`: each class's letter then its length), or null when
 * they are not for `text` (they do not add up to its length: the line is shown plain then).
 * The empty string (a plain line) is null too.
 */
export function tokensOf(encoded: string | undefined, text: string): Token[] | null {
  if (!encoded) return null;
  const out: Token[] = [];
  let total = 0;
  let i = 0;
  while (i < encoded.length) {
    const cls = encoded.charCodeAt(i) - 97;
    if (cls < 0 || cls >= SYNTAX_CLASSES.length) return null;
    i++;
    let len = 0;
    const start = i;
    while (i < encoded.length && encoded.charCodeAt(i) >= 48 && encoded.charCodeAt(i) <= 57) len = len * 10 + encoded.charCodeAt(i++) - 48;
    if (i === start || len === 0) return null;
    out.push({ len, cls });
    total += len;
  }
  return total === text.length ? out : null;
}

/** A piece of a line as drawn: its text, a mark (the changed part, trailing whitespace) and its syntax class. */
export type Piece = {
  text: string;
  mark?: "word" | "ws";
  syn?: (typeof SYNTAX_CLASSES)[number];
  /** A changed part cut into several pieces (by tokens): which of them this is, so only its ends are rounded. */
  cut?: "start" | "middle" | "end";
};

/**
 * `text` in the pieces it is drawn in: cut where the changed part (`word`, from..to), the
 * trailing whitespace (from `ws`; its length when none) and the syntax tokens (`tokens`, null
 * when plain) start and end, so a changed range can cut through a token and each piece has
 * its mark and its class. The pieces' texts are `text`, in order, whole.
 */
export function piecesOf(text: string, word: [number, number] | null, ws: number, tokens: Token[] | null): Piece[] {
  const cuts = new Set<number>([0, text.length]);
  if (word) {
    cuts.add(word[0]);
    cuts.add(word[1]);
  }
  if (ws < text.length) cuts.add(ws);
  const classAt: number[] = [];
  if (tokens) {
    let at = 0;
    for (const t of tokens) {
      cuts.add(at);
      classAt.push(at);
      at += t.len;
    }
  }
  const at = [...cuts].filter((c) => c >= 0 && c <= text.length).sort((a, b) => a - b);
  const out: Piece[] = [];
  let k = 0;
  for (let n = 0; n + 1 < at.length; n++) {
    const [a, b] = [at[n], at[n + 1]];
    if (b <= a) continue;
    const piece: Piece = { text: text.slice(a, b) };
    const mark = a >= ws ? "ws" : word && a >= word[0] && b <= word[1] ? "word" : undefined;
    if (mark) piece.mark = mark;
    if (mark === "word" && word && (a > word[0] || b < word[1])) piece.cut = a === word[0] ? "start" : b === word[1] ? "end" : "middle";
    if (tokens) {
      while (k + 1 < classAt.length && classAt[k + 1] <= a) k++;
      const cls = tokens[k]?.cls ?? 0;
      if (cls > 0) piece.syn = SYNTAX_CLASSES[cls];
    }
    out.push(piece);
  }
  return out;
}

// What the HTML parser would change in a line's text if it came as itself: the markup
// characters, and a carriage return (the parser makes CR, and CR LF, a line feed, which breaks
// the row). As a character reference a CR stays a CR, as it is in a text node.
//
// A line or paragraph separator (U+2028, U+2029) is kept too, in a box of its own (`.sep`,
// an inline block in the view): WebKit breaks the line at one even where the text keeps its
// white space, and the row is one line high whatever its text. The break stays inside the box.
// (A line with a NUL is drawn piece by piece, and boxes them the same way: `separated`.)
const ESCAPES: Record<string, string> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
  "\r": "&#13;",
  "\u2028": '<span class="sep">\u2028</span>',
  "\u2029": '<span class="sep">\u2029</span>',
};

/** `text` safe as HTML text, every character kept as it is. */
const escapeHtml = (text: string) => text.replace(/[&<>"'\r\u2028\u2029]/g, (c) => ESCAPES[c]);

/**
 * Whether a line's pieces can be drawn as HTML (`piecesHtml`) with exactly their text: not
 * when one holds a NUL, which the HTML parser drops and no character reference gives back
 * (`&#0;` is U+FFFD). Such a line (a file git is told is text) is drawn piece by piece.
 */
export const drawnAsHtml = (pieces: Piece[]): boolean => pieces.every((p) => !p.text.includes("\0"));

/**
 * `text` in parts, each line or paragraph separator a part of its own: what a line drawn
 * piece by piece (see `drawnAsHtml`) boxes as `piecesHtml` does.
 */
export const separated = (text: string): string[] => (/[\u2028\u2029]/.test(text) ? text.split(/([\u2028\u2029])/).filter((part) => part !== "") : [text]);

/** Whether `part` (of `separated`) is a line or paragraph separator. */
export const isSeparator = (part: string): boolean => part === "\u2028" || part === "\u2029";

/** The class of piece `p`: its mark, where a changed part cut in pieces is, and its syntax colour. */
export function pieceClass(p: Piece): string {
  return [p.mark, p.cut && `cut-${p.cut}`, p.syn && `syn-${p.syn}`].filter(Boolean).join(" ");
}

/**
 * A line's pieces as the HTML of its text cell: each marked or coloured piece a span, the rest
 * bare text, all of it escaped. One string per row is far cheaper to draw and to take away
 * than a component per piece, and its text (what is selected and copied) is the line's own.
 */
export function piecesHtml(pieces: Piece[]): string {
  let out = "";
  for (const p of pieces) {
    const text = escapeHtml(p.text);
    out += p.mark || p.syn ? `<span class="${pieceClass(p)}">${text}</span>` : text;
  }
  return out;
}
