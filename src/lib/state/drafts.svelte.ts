// What the user was writing, kept across a quit or an update by the core, in gg's own config
// folder (drafts.json; never in a repository): a commit message per worktree, a pull request's
// title and description per branch, a reply or comment per pull request thread. Each is kept
// under a key naming what it is for, so it comes back only for the same target; an empty text
// (sent, committed, discarded) takes it away. Read once at start; written a moment after the
// last keystroke.

import { api } from "../ipc";

/** The drafts as kept, by key; `loaded` once read (they fill empty fields then). */
export const kept = $state({ loaded: false, drafts: {} as Record<string, string> });

/** How long after the last change a draft is written, ms. */
const WRITE_AFTER_MS = 400;
const timers = new Map<string, ReturnType<typeof setTimeout>>();

/** Reads the kept drafts (once, at start). */
export async function loadDrafts(): Promise<void> {
  try {
    kept.drafts = await api.drafts();
  } catch {
    // None, then: writing still works.
  }
  kept.loaded = true;
}

/** The draft kept for `key`, if any. */
export function keptDraft(key: string): string | undefined {
  const text = kept.drafts[key];
  return text === undefined || text === "" ? undefined : text;
}

/** Keeps `text` for `key` (empty: takes it away), written a moment later. */
export function keepDraft(key: string, text: string): void {
  if ((kept.drafts[key] ?? "") === text) return;
  if (text === "") delete kept.drafts[key];
  else kept.drafts[key] = text;
  clearTimeout(timers.get(key));
  timers.set(
    key,
    setTimeout(() => {
      timers.delete(key);
      api.setDraft(key, text).catch(() => {});
    }, WRITE_AFTER_MS),
  );
}

/** The keys drafts are kept under. */
export const draftKey = {
  /** The commit message of the worktree at `path`. */
  commit: (path: string) => `commit:${path}`,
  /** The pull request form (title and description, as JSON) of `branch` in the repository at `root`. */
  pr: (root: string, branch: string) => `pr:${root}\n${branch}`,
  /** A reply in `thread` (null: a comment on the conversation) of pull request `number` of `scope` (a repository). */
  reply: (scope: string, number: number, thread: string | null) => `reply:${scope}\n${number}\n${thread ?? ""}`,
};
