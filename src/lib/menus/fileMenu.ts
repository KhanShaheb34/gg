// The menu of a file's row (the commit panel's files, a commit's in its details, Committed on
// branch, a pull request's Files changed): Show changes first where the row can show them (the
// diff view), History and blame for a file of an open repository (the sheet of that name),
// Copy path always; Open in editor and the file manager's Reveal only for a file
// there is in the active worktree (the core opens files of it, and refuses a path outside it).
// A changed file of the Commit tab also has Stash and Discard: of that file, or of every
// ticked file when it is one of several ticked (as a selection's menu acts on the selection).

import { revealLabel } from "../platform";
import { item, SEPARATOR } from "./common";
import type { MenuItem } from "./types";

export type FileTarget = {
  /** Relative to the worktree. */
  path: string;
  /**
   * Why it cannot be opened from here, if it cannot: deleted, in a worktree that is not the
   * active one, of a repository that is not open.
   */
  notHere?: string;
  /** The name HEAD has it under, for its History, where that is another (a rename staged, not committed yet). */
  headPath?: string;
};

/** What Stash and Discard of a Commit tab row act on, and why they cannot now (if they cannot). */
export type Uncommitted = {
  /** How many files: 1 (the row's), or every ticked file when the row is one of several. */
  count: number;
  disabledReason?: string;
};

/**
 * The items of `file`'s menu; `changes`: its row can show its changes; `history`: its history
 * and blame can be shown; `uncommitted`: it is a changed file of the Commit tab, which can be
 * stashed or discarded.
 */
export function fileMenu(file: FileTarget, changes = false, uncommitted?: Uncommitted, history = false): MenuItem[] {
  const why = file.notHere;
  const several = uncommitted !== undefined && uncommitted.count > 1;
  const first = [...(changes ? [item("file.diff", "Show changes")] : []), ...(history ? [item("file.history", "History and blame…")] : [])];
  return [
    ...(first.length > 0 ? [...first, SEPARATOR] : []),
    item("file.copy", "Copy path"),
    SEPARATOR,
    item("file.editor", "Open in editor", { disabledReason: why }),
    item("file.reveal", revealLabel(), { disabledReason: why }),
    ...(uncommitted
      ? [
          SEPARATOR,
          item("file.stash", several ? `Stash the ${uncommitted.count} ticked files…` : "Stash changes…", {
            disabledReason: uncommitted.disabledReason,
          }),
          item("file.discard", several ? `Discard changes in the ${uncommitted.count} ticked files…` : "Discard changes…", {
            danger: true,
            disabledReason: uncommitted.disabledReason,
          }),
        ]
      : []),
  ];
}
