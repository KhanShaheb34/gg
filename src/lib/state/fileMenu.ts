// Opens a file row's menu (menus/fileMenu.ts) and does what is picked: its changes shown, the
// path copied ("Copied" beside the row), the file opened in the editor or shown in the file
// manager.

import { copyText } from "../copied";
import { fileMenu, type FileTarget, type Uncommitted } from "../menus/fileMenu";
import { openInEditor, revealFile } from "./editor";
import { openMenu } from "./overlays.svelte";

/**
 * The menu of `file` at `at` (a right-click's point, or the row's corner from the keyboard).
 * `repoId`: the open repository whose active worktree holds it (null: none, Copy path only).
 * `row`: the row, for "Copied". `showChanges`: shows its changes (Show changes, first), when
 * the row can. `uncommitted`: the row is a changed file of the Commit tab, with what Stash and
 * Discard do there.
 */
export function openFileMenu(
  repoId: number | null,
  file: FileTarget,
  at: { x: number; y: number },
  row: Element | null,
  keyboard = false,
  showChanges?: () => void,
  uncommitted?: Uncommitted & { stash: () => void; discard: () => void },
): void {
  const target = repoId === null ? { ...file, notHere: file.notHere ?? "Its repository is not open in gg" } : file;
  openMenu(at, fileMenu(target, showChanges !== undefined, uncommitted), (id) => {
    if (id === "file.diff") showChanges?.();
    else if (id === "file.stash") uncommitted?.stash();
    else if (id === "file.discard") uncommitted?.discard();
    else if (id === "file.copy") void copyText(file.path, "path", row);
    else if (id === "file.editor" && repoId !== null) void openInEditor(repoId, file.path);
    else if (id === "file.reveal" && repoId !== null) void revealFile(repoId, file.path);
  }, { keyboard, repoId });
}
