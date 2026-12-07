// The menu of a commit row.

import type { CommitRow, RepoSnapshot } from "../types";
import { firstReason, inProgressReason, item, SEPARATOR, shown } from "./common";
import type { MenuItem } from "./types";

export function commitMenu(row: CommitRow, snap: RepoSnapshot): MenuItem[] {
  const busy = inProgressReason(snap);
  const detached = snap.head.branch === null;
  const isHead = row.hash === snap.head.hash;
  const current = detached ? "HEAD" : shown(snap.head.branch!);
  const first = row.parents.length === 0 ? "It is the first commit: there is none before it" : undefined;
  const merge = row.isMerge ? "It is a merge" : undefined;
  return [
    item("checkout", "Check out this commit", {
      disabledReason: firstReason(detached && isHead ? "HEAD is already detached at this commit" : undefined, busy),
    }),
    SEPARATOR,
    item("branch.create", "Create branch here…"),
    item("tag.create", "Create tag here…"),
    item("worktree.create", "Create worktree here…"),
    SEPARATOR,
    item("cherry_pick", "Cherry-pick…", {
      disabledReason: firstReason(isHead ? "This commit is already HEAD" : undefined, busy),
    }),
    item("revert", "Revert…", { disabledReason: busy }),
    item("reset", `Reset ${current} to here`, {
      submenu: [
        item("reset.soft", "Soft: keep changes, staged"),
        item("reset.mixed", "Mixed: keep changes, unstaged"),
        item("reset.hard", "Hard: discard all changes", { danger: true }),
      ],
    }),
    // What changes commits already made, of the branch checked out: one line here, the rest
    // inside. The core refuses a commit that is not one of them, saying why.
    item("edit", "Edit commit", {
      submenu: [
        item("edit.message", "Edit message…", { disabledReason: busy }),
        item("edit.squash", "Squash into the commit before…", { disabledReason: firstReason(first, merge, busy) }),
        SEPARATOR,
        item("edit.up", "Move up", {
          disabledReason: firstReason(isHead ? "It is the newest commit already" : undefined, merge, busy),
        }),
        item("edit.down", "Move down", { disabledReason: firstReason(first, merge, busy) }),
      ],
    }),
    SEPARATOR,
    item("copy.hash", "Copy hash"),
    item("copy.message", "Copy message"),
  ];
}
