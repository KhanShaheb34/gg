// The diff view of each repository tab, and one for the Pull requests page: the file it shows,
// the list it was opened from (its files, in that list's order, for previous and next), the
// core's answer, and reading it again. Kept here, outside the components, so a tab left and
// come back to shows it as it was. Read-only: nothing here writes to a repository.
//
// A newer request for the same view stops the older one's git in the core; the UI keeps only
// the answer to the newest request. Opened on another file, the view is empty until its answer
// comes (the view says "Reading" only once it takes a moment); read again for the same file (it
// changed on disk), the old answer stays until the new one replaces it.

import { api, CoreError } from "../ipc";
import type { DiffLine, DiffSource, FileDiff } from "../types";
import { app, reportError } from "./app.svelte";

/** A file a diff can be shown for, as a list has it. */
export type DiffFile = {
  path: string;
  /** Its name before a rename or a copy. */
  oldPath: string | null;
  status: FileDiff["status"];
  /** A pull request's file: the lines GitHub gave (null: none). */
  patch?: string | null;
  /** A pull request's file: GitHub counted lines added or removed (a rename without its lines then had some left out). */
  linesChanged?: boolean;
};

/**
 * Where the file is shown from: the Commit tab's list (a worktree's changes), a commit's files
 * in its details, Committed on branch (the branch's commits from its merge base), a pull
 * request's Files changed.
 */
export type DiffOrigin =
  | { kind: "worktree"; worktree: string }
  | { kind: "commit"; commit: string; parents: string[] }
  | { kind: "branch"; worktree: string; from: string; to: string }
  | { kind: "pr"; key: string };

/** One view's diff. */
export class DiffState {
  /** The list it was opened from; null while closed. */
  origin: DiffOrigin | null = $state.raw(null);
  /** That list's files, in its order. */
  files: DiffFile[] = $state.raw([]);
  /** The file shown; null while closed. */
  file: DiffFile | null = $state.raw(null);
  /** The core's answer for it (null until it comes, or after a failure on another file). */
  diff: FileDiff | null = $state.raw(null);
  /** Why it could not be read, if the last read failed. */
  error: string | null = $state(null);
  loading = $state(false);
  /** The user asked to see this file even though it is large (Show anyway). */
  anyway = $state(false);
  /** Bumped when another file is shown: the view starts at its top. */
  shown = $state(0);
  /** The number of the newest read; an older answer is dropped. */
  asked = 0;
  /**
   * The syntax colours of `diff`: each line's tokens (hunk by hunk, as `rowsOf` numbers them),
   * for that diff only. `provisional`: carried over from the file's previous read (a line whose
   * text is unchanged keeps its colours) until the core's answer for this read comes.
   */
  colours: Colours | null = $state.raw(null);

  /** `host`: the repository tab's id, or null for the Pull requests page. */
  constructor(readonly host: number | null) {}

  get open(): boolean {
    return this.file !== null;
  }
}

/** A diff's syntax colours. */
export type Colours = { diff: FileDiff; lines: string[]; provisional?: boolean; partial?: boolean };

const states = new Map<string, DiffState>();

/** The diff view of repository tab `host` (null: the Pull requests page). */
export function diffOf(host: number | null): DiffState {
  const key = host === null ? "inbox" : String(host);
  let s = states.get(key);
  if (!s) states.set(key, (s = new DiffState(host)));
  return s;
}

/** Forgets the diff view of a closed tab. */
export function forgetDiff(host: number): void {
  states.delete(String(host));
}

/** Whether `a` and `b` are the same list. */
export function sameOrigin(a: DiffOrigin | null, b: DiffOrigin | null): boolean {
  if (a === null || b === null || a.kind !== b.kind) return false;
  switch (a.kind) {
    case "worktree":
      return a.worktree === (b as typeof a).worktree;
    case "commit":
      return a.commit === (b as typeof a).commit;
    case "branch":
      return a.worktree === (b as typeof a).worktree && a.from === (b as typeof a).from && a.to === (b as typeof a).to;
    case "pr":
      return a.key === (b as typeof a).key;
  }
}

/** The path the view shows when it was opened from `origin`'s list, else null: that list's current row. */
export function currentIn(state: DiffState, origin: DiffOrigin): string | null {
  return state.file !== null && sameOrigin(state.origin, origin) ? state.file.path : null;
}

/** What the core compares for `file` of `origin`'s list (null: a pull request's, read from its lines). */
export function sourceOf(origin: DiffOrigin, file: DiffFile): DiffSource | null {
  switch (origin.kind) {
    case "worktree":
      return { kind: "worktree", worktree: origin.worktree, ...(file.status === "?" ? { untracked: true } : {}) };
    case "commit":
      return { kind: "commits", from: origin.parents[0] ?? null, to: origin.commit };
    case "branch":
      return { kind: "commits", from: origin.from, to: origin.to };
    case "pr":
      return null;
  }
}

/** The name of the view in the core: a newer request for it stops an older one. */
const viewName = (host: number | null) => `diff-${host ?? "inbox"}`;

/**
 * Shows `file` of `origin`'s list (`files`, in its order) in the view: read afresh, from its
 * top; the same file of the same list only takes the list's files.
 */
export function openDiff(state: DiffState, origin: DiffOrigin, files: DiffFile[], file: DiffFile): void {
  const same = sameOrigin(state.origin, origin) && state.file?.path === file.path && state.file.oldPath === file.oldPath;
  state.origin = origin;
  state.files = files;
  if (same && (state.diff !== null || state.loading)) {
    state.file = file;
    return;
  }
  // What was coloured ahead for the file shown before is let be; no more of it is started.
  aheadSeq++;
  clearTimeout(aheadTimer);
  state.file = file;
  state.diff = null;
  state.colours = null;
  state.error = null;
  state.anyway = false;
  state.shown++;
  void loadDiff(state);
}

/** Closes the view. */
export function closeDiff(state: DiffState): void {
  state.asked++;
  // Nothing more is coloured ahead for it.
  aheadSeq++;
  clearTimeout(aheadTimer);
  state.origin = null;
  state.file = null;
  state.files = [];
  state.diff = null;
  state.colours = null;
  state.error = null;
  state.loading = false;
  state.anyway = false;
}

/** The file `delta` places from the one shown in its list, or null at either end. */
export function fileAt(state: DiffState, delta: 1 | -1): DiffFile | null {
  if (!state.file) return null;
  const at = state.files.findIndex((f) => f.path === state.file!.path);
  if (at < 0) return null;
  return state.files[at + delta] ?? null;
}

/** Shows the next (1) or previous (-1) file of the list, if there is one; whether it moved. */
export function stepDiff(state: DiffState, delta: 1 | -1): boolean {
  const next = fileAt(state, delta);
  if (!next || !state.origin) return false;
  openDiff(state, state.origin, state.files, next);
  return true;
}

/** Reads the file shown again past gg's own cap (Show anyway). */
export function showAnyway(state: DiffState): void {
  state.anyway = true;
  state.diff = null;
  state.colours = null;
  void loadDiff(state);
}

/** Error messages the core gives a request a newer one took the place of. */
const STOPPED = "Stopped.";

/**
 * Reads the file shown, for the newest request only. A failure keeps what is shown when it is
 * of the same file (`keep`, a read again), else empties it, and says why.
 */
export async function loadDiff(state: DiffState, keep = false): Promise<void> {
  const file = state.file;
  const origin = state.origin;
  if (!file || !origin) return;
  const n = ++state.asked;
  state.loading = true;
  try {
    const source = sourceOf(origin, file);
    const got =
      source === null
        ? await api.patchDiff(file.path, file.oldPath, file.status, file.patch ?? null, file.linesChanged ?? false, viewName(state.host))
        : await api.fileDiff(state.host ?? 0, viewName(state.host), source, file.path, file.oldPath, state.anyway);
    if (n !== state.asked) return;
    const before = state.colours;
    state.diff = got;
    state.error = null;
    // Read again: the colours of lines whose text did not change stay until the new ones come.
    state.colours = before && before.diff.path === got.path && got.syntax !== undefined ? carried(before, got) : null;
    if (got.syntax !== undefined) void loadColours(state, n, got, got.syntax);
  } catch (e) {
    if (n !== state.asked) return;
    if (e instanceof CoreError && e.message === STOPPED) return;
    state.error = e instanceof Error ? e.message : String(e);
    if (!keep) {
      state.diff = null;
      state.colours = null;
    }
  } finally {
    if (n === state.asked) state.loading = false;
  }
}

/** The lines of a diff, hunk by hunk. */
function linesOf(diff: FileDiff): DiffLine[] {
  return diff.body.kind === "text" ? diff.body.hunks.flatMap((h) => h.lines) : [];
}

/** `before`'s colours of the lines `diff` still has (the same kind and text), for `diff`. */
function carried(before: Colours, diff: FileDiff): Colours {
  const kept = new Map<string, string>();
  linesOf(before.diff).forEach((l, i) => {
    const t = before.lines[i];
    if (t) kept.set(`${l.kind}\n${l.text}`, t);
  });
  return { diff, lines: linesOf(diff).map((l) => kept.get(`${l.kind}\n${l.text}`) ?? ""), provisional: true };
}

/** How long a view rests on a file before its neighbours are coloured ahead (ms). */
const AHEAD_AFTER_MS = 150;
/** How long the pointer rests on a file of a list before it is coloured ahead (ms). */
const HOVER_AFTER_MS = 100;

/** The core's view for colouring ahead: its own, so it never stops the file shown. */
const aheadName = (host: number | null) => `diff-${host ?? "inbox"}-ahead`;

let aheadSeq = 0;
let aheadTimer: ReturnType<typeof setTimeout> | undefined;

/**
 * Colours `files` of `origin`'s list ahead, one after another, after `delay` ms: their diffs are
 * read and coloured into the core's cache (nothing is shown), so opening one finds its colours
 * ready. A newer call (another file shown, another row hovered) drops this one. A pull
 * request's files are not (their lines come with the list; they colour quickly).
 */
function colourAhead(state: DiffState, origin: DiffOrigin, files: DiffFile[], delay: number): void {
  const seq = ++aheadSeq;
  clearTimeout(aheadTimer);
  if (files.length === 0) return;
  aheadTimer = setTimeout(async () => {
    for (const f of files) {
      if (seq !== aheadSeq || !app.settings.diffSyntax) return;
      const source = sourceOf(origin, f);
      if (!source) continue;
      try {
        const d = await api.fileDiff(state.host ?? 0, aheadName(state.host), source, f.path, f.oldPath, false);
        if (seq !== aheadSeq || !app.settings.diffSyntax) return;
        if (d.syntax !== undefined) await api.diffSyntax(d.syntax);
      } catch {
        // Only ahead: nothing to say.
      }
    }
  }, delay);
}

/**
 * The pointer rests on `file` of `origin`'s list (`state` the view it would open in): it is
 * coloured ahead, so a click finds its colours ready (and its language's definitions read).
 */
export function hoverDiffFile(state: DiffState, origin: DiffOrigin, file: DiffFile): void {
  if (!app.settings.diffSyntax) return;
  if (sameOrigin(state.origin, origin) && state.file?.path === file.path) return;
  colourAhead(state, origin, [file], HOVER_AFTER_MS);
}

/** Resolves once the next frame is painted (at once where there are no frames: tests). */
function afterPaint(): Promise<void> {
  return new Promise((done) => {
    if (typeof requestAnimationFrame !== "function") done();
    else requestAnimationFrame(() => setTimeout(done, 0));
  });
}

/**
 * Asks for `diff`'s syntax colours once its lines are painted (the core started on them as it
 * read the diff, on its own threads) and lays them over it, the first rows' then every row's, for
 * read `n` only; none (the file stays plain, a failure) takes away colours carried over from a
 * previous read.
 */
async function loadColours(state: DiffState, n: number, diff: FileDiff, ticket: number): Promise<void> {
  // The core started on them as it read the diff, at a low priority. They are asked for at
  // once (the first rows', then every row's), and laid over the lines once those are painted:
  // the plain lines are never held back for them.
  const painted = afterPaint();
  const current = () => n === state.asked && state.diff === diff && app.settings.diffSyntax;
  for (const first of [true, false]) {
    // Superseded, or the setting turned off meanwhile: nothing more is asked for.
    if (!current()) return;
    let answer: { lines: string[]; done: boolean } | null = null;
    try {
      answer = await api.diffSyntax(ticket, first);
    } catch {
      // Plain, then.
    }
    await painted;
    if (!current()) return;
    if (!answer) {
      // Plain: colours carried over from a previous read go; first rows already laid stay.
      if (state.colours?.diff !== diff || state.colours.provisional) state.colours = null;
      return;
    }
    // The first rows over what was carried over from a previous read (the rest keep theirs).
    const before = state.colours?.diff === diff && state.colours.provisional ? state.colours.lines : [];
    const lines = answer.done ? answer.lines : [...answer.lines, ...before.slice(answer.lines.length)];
    state.colours = { diff, lines, ...(answer.done ? {} : { partial: true, provisional: before.length > 0 }) };
    if (answer.done) {
      // Resting on it: the files before and after it in its list are coloured ahead, so [ and ]
      // land on colours kept.
      const origin = state.origin;
      const near = [fileAt(state, 1), fileAt(state, -1)].filter((f): f is DiffFile => f !== null);
      if (origin) colourAhead(state, origin, near, AHEAD_AFTER_MS);
      return;
    }
  }
}

/**
 * "Syntax colours in diffs" was turned on or off (the settings): off, every view shows its
 * lines plain at once; on, each view's file is read again, for its colours.
 */
export function diffSyntaxChanged(on: boolean): void {
  // Nothing more is coloured ahead (on again, the file shown starts it anew).
  aheadSeq++;
  clearTimeout(aheadTimer);
  for (const state of states.values()) {
    if (!on) {
      state.colours = null;
      continue;
    }
    if (state.diff && state.diff.body.kind === "text") void loadDiff(state, true);
  }
}

/**
 * The list's files changed (the Commit tab read them again, a pull request's files were read
 * again): the view takes them; when the file shown is no longer among them (committed, put
 * back), it shows the one in its place, else the one before. With none left, a Commit tab file
 * is read again as a tracked one (it says it has no changes now; an untracked file is never
 * read from the disk again once its list no longer has it), and a pull request's view closes.
 * A pull request's file whose lines GitHub now gives differently is read again from them.
 */
export function followList(state: DiffState, origin: DiffOrigin, files: DiffFile[]): void {
  if (!state.file || !sameOrigin(state.origin, origin)) return;
  const was = state.files.findIndex((f) => f.path === state.file!.path);
  state.files = files;
  const still = files.find((f) => f.path === state.file!.path);
  if (still) {
    const lines = still.patch !== state.file.patch || still.linesChanged !== state.file.linesChanged;
    // Its status may have moved (staged as new, conflicts resolved).
    if (lines || still.status !== state.file.status || still.oldPath !== state.file.oldPath) state.file = still;
    if (lines && origin.kind === "pr") void loadDiff(state, true);
    return;
  }
  if (files.length === 0) {
    if (origin.kind === "pr") {
      closeDiff(state);
      return;
    }
    if (state.file.status === "?") state.file = { ...state.file, status: "M" };
    void loadDiff(state, true);
    return;
  }
  const next = files[Math.min(Math.max(0, was), files.length - 1)];
  openDiff(state, origin, files, next);
}

/** The number of the newest wrap request: an older one's answer changes nothing. */
let wrapAsked = 0;
/** Wrap requests not answered yet. */
let wrapPending = 0;
/** The wrap setting as saved before the requests not answered yet (what a failure goes back to). */
let wrapSaved = false;

/**
 * Turns the view's wrapping of long lines on or off: kept in the settings. Only the newest
 * request's answer counts: an older one finishing last, saved or failed, changes nothing.
 */
export async function setDiffWrap(on: boolean): Promise<void> {
  const n = ++wrapAsked;
  if (wrapPending === 0) wrapSaved = app.settings.diffWrap;
  wrapPending++;
  app.settings = { ...app.settings, diffWrap: on };
  try {
    const saved = await api.updateSettings({ diffWrap: on });
    wrapSaved = saved.diffWrap;
    if (n !== wrapAsked) return;
    app.settings = { ...app.settings, diffWrap: saved.diffWrap };
  } catch (e) {
    if (n !== wrapAsked) return;
    app.settings = { ...app.settings, diffWrap: wrapSaved };
    reportError(e, "Could not keep the wrap setting");
  } finally {
    wrapPending--;
  }
}

/** The list element a view opened from `origin` hands the focus back to when it closes. */
export function listOf(origin: DiffOrigin | null): HTMLElement | null {
  if (!origin) return null;
  return document.querySelector<HTMLElement>(`[data-diff-list="${origin.kind}"]`);
}
