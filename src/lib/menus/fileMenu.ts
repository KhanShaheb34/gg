// The menu of a file's row (the commit panel's files, a commit's in its details, Committed on
// branch, a pull request's Files changed): Show changes first where the row can show them (the
// diff view), Copy path always; Open in editor and the file manager's Reveal only for a file
// there is in the active worktree (the core opens files of it, and refuses a path outside it).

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
};

/** The items of `file`'s menu; `changes`: its row can show its changes. */
export function fileMenu(file: FileTarget, changes = false): MenuItem[] {
  const why = file.notHere;
  return [
    ...(changes ? [item("file.diff", "Show changes"), SEPARATOR] : []),
    item("file.copy", "Copy path"),
    SEPARATOR,
    item("file.editor", "Open in editor", { disabledReason: why }),
    item("file.reveal", revealLabel(), { disabledReason: why }),
  ];
}
