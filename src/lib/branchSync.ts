// The sync control beside Fetch: how the current branch stands with its upstream (↓ behind,
// ↑ ahead; 0 when level, quiet, never gone), or Publish when it has none (Publish to GitHub
// when the repository has no remote at all: a repository made there through gh), and what clicking
// each does (⌘⇧↑ and ⌘⇧↓ do the same). The counts are the snapshot's, the
// same the branch's label in the graph shows, so a fetch that lands updates them. Each runs
// the request its branch menu's item sends: Pull, the current branch's pull (the core's
// notices, the merge-or-rebase choice for a diverged branch, conflicts and the command log
// as there); Push, to the branch's upstream when it has the branch's name (git's own default),
// else the Push dialog, which names where a push goes.

import { visibleText } from "./format";
import { commits, inProgressReason, shown } from "./menus/common";
import type { OpRequest, RepoSnapshot } from "./types";

export type SyncPull = {
  count: number;
  /** Its tooltip and accessible name: "Pull 9 commits from origin/main". */
  title: string;
  request: OpRequest;
  /** Why it cannot run now, if it cannot. */
  disabledReason: string | undefined;
};

export type SyncPush = {
  count: number;
  /** Its accessible name: "Push 2 commits to origin/main", "Push 2 commits…" (the dialog). */
  title: string;
  /** More for its tooltip, after the title: why a push would be refused, or what the dialog is for. */
  note: string | null;
  /** The push to its upstream; null: the Push dialog instead (an upstream of another name). */
  request: OpRequest | null;
  disabledReason: string | undefined;
};

/** The current branch has no upstream: Publish, through the Push dialog (as its menu's Push). */
export type SyncPublish = {
  /** Its tooltip and accessible name: "Publish feature/x to a remote…". */
  title: string;
  disabledReason: string | undefined;
};

export type BranchSync = {
  branch: string;
  /** "origin/main"; null when the branch has none (Publish). */
  upstream: string | null;
  /** The pull of the current branch from its upstream: there while it has one, its count 0 when level. */
  pull: SyncPull | null;
  /** The push to its upstream on a remote: there while it has one, its count 0 when level. */
  push: SyncPush | null;
  /** No upstream: Publish. */
  publish: SyncPublish | null;
};

/**
 * How the active worktree's branch stands with its upstream, in one place that does not move:
 * pull and push with their counts (0 when level, quiet), or Publish for a branch that has no
 * upstream yet (or one whose remote branch is gone). Null when there is nothing to offer: HEAD
 * detached or unborn, the repository has no remote, or the worktrees not read yet.
 */
export function branchSync(snap: RepoSnapshot): BranchSync | null {
  const branch = snap.head.branch;
  if (branch === null || snap.head.hash === null || snap.remotes.length === 0) return null;
  const wt = snap.worktrees.find((w) => w.path === snap.activeWorktree);
  if (!wt || wt.branch !== branch) return null;

  // Every action waits its turn in the core; while one runs, the counts are about to change.
  const running = snap.op === null ? undefined : `Wait for ${visibleText(snap.op.title)} to end`;

  // No upstream (or a remote it names that is gone): published through the Push dialog, which
  // names where it goes, as the branch's menu does.
  const configured = wt.upstream;
  const remote = configured?.remote != null && snap.remotes.includes(configured.remote) ? configured.remote : null;
  const local = configured !== null && configured.remote === ".";
  if (configured === null || (remote === null && !local)) {
    return { branch, upstream: null, pull: null, push: null, publish: { title: `Publish ${shown(branch)} to a remote…`, disabledReason: running } };
  }
  const { name: upstream, ahead, behind } = configured;

  const pull: SyncPull = {
    count: behind,
    title: behind > 0 ? `Pull ${commits(behind)} from ${shown(upstream)}` : `Pull from ${shown(upstream)}`,
    request: { op: "pull", branch, mode: "default", expectHead: snap.head, expectWorktree: snap.activeWorktree },
    disabledReason: running ?? inProgressReason(snap),
  };

  // Pushing goes to a remote: an upstream that is a local branch (remote ".") has nothing to
  // push to. The remote and its branch as configured, never split out of the short name: with
  // remotes "up" and "up/stream", "up/stream/main" can be either's.
  let push: SyncPush | null = null;
  if (remote !== null) {
    const sameNamed = configured.branch === branch;
    const refused =
      behind > 0
        ? `${shown(upstream)} has ${commits(behind)} that ${shown(branch)} does not: git refuses the push until you pull them, or force push.`
        : null;
    const nothing = ahead === 0 ? `Nothing to push: ${shown(branch)} has no commits that ${shown(upstream)} does not` : undefined;
    push = sameNamed
      ? {
          count: ahead,
          title: ahead > 0 ? `Push ${commits(ahead)} to ${shown(upstream)}` : `Push to ${shown(upstream)}`,
          note: refused,
          request: { op: "push", branch, remote, to: null, force: false },
          disabledReason: running ?? nothing,
        }
      : {
          count: ahead,
          title: ahead > 0 ? `Push ${commits(ahead)}…` : "Push…",
          note: `Its upstream, ${shown(upstream)}, has another name: choose where the push goes.`,
          request: null,
          disabledReason: running ?? nothing,
        };
  }
  return { branch, upstream, pull, push, publish: null };
}

/** The repository has no remote: Publish to GitHub (a repository made there through gh, as its origin). */
export type SyncGitHub = {
  branch: string;
  /** Its tooltip and accessible name: "Publish main to GitHub…". */
  title: string;
  disabledReason: string | undefined;
};

/**
 * Publish to GitHub, for a repository with no remote and a branch checked out (one with no
 * commit yet too: the repository is made empty, and nothing is pushed); null otherwise (it has
 * a remote, or HEAD is detached).
 */
export function publishToGitHub(snap: RepoSnapshot): SyncGitHub | null {
  const branch = snap.head.branch;
  if (branch === null || snap.remotes.length > 0) return null;
  const running = snap.op === null ? undefined : `Wait for ${visibleText(snap.op.title)} to end`;
  return { branch, title: `Publish ${shown(branch)} to GitHub…`, disabledReason: running };
}
