import { describe, expect, it } from "vitest";
import { branchSync, publishToGitHub } from "./branchSync";
import { DETACHED, HEAD_HASH, inProgress, RUNNING, snap, UNBORN, worktree } from "./menus/menuTestData";
import type { RepoSnapshot, WorktreeInfo } from "./types";

type Upstream = NonNullable<WorktreeInfo["upstream"]>;

/**
 * An upstream as the core sends it: its remote and branch as configured are, unless given,
 * what comes before and after the first "/" of its name ("develop", without one: a local
 * branch, remote ".").
 */
function up(u: Omit<Upstream, "remote" | "branch"> & Partial<Upstream>): Upstream {
  const at = u.name.indexOf("/");
  return { remote: at < 0 ? "." : u.name.slice(0, at), branch: at < 0 ? u.name : u.name.slice(at + 1), ...u };
}

/** A snapshot whose active worktree (/r) has `main` checked out with `upstream`. */
function on(upstream: Parameters<typeof up>[0] | null, overrides: Partial<RepoSnapshot> = {}): RepoSnapshot {
  return snap({
    worktrees: [
      worktree({ path: "/r", branch: "main", head: HEAD_HASH, isMain: true, active: true, upstream: upstream && up(upstream) }),
      worktree({ upstream: up({ name: "origin/feature/x", ahead: 3, behind: 4 }) }),
    ],
    ...overrides,
  });
}

describe("branchSync", () => {
  it("behind: a pull of the current branch, as its menu's Pull sends it", () => {
    const s = branchSync(on({ name: "origin/main", ahead: 0, behind: 9 }))!;
    expect(s.branch).toBe("main");
    expect(s.upstream).toBe("origin/main");
    expect(s.publish).toBeNull();
    // Nothing to push: there, its count 0, waiting.
    expect(s.push).toMatchObject({ count: 0, title: "Push to origin/main", disabledReason: "Nothing to push: main has no commits that origin/main does not" });
    expect(s.pull).toEqual({
      count: 9,
      title: "Pull 9 commits from origin/main",
      request: { op: "pull", branch: "main", mode: "default", expectHead: { branch: "main", hash: HEAD_HASH }, expectWorktree: "/r" },
      disabledReason: undefined,
    });
    expect(branchSync(on({ name: "origin/main", ahead: 0, behind: 1 }))!.pull!.title).toBe("Pull 1 commit from origin/main");
  });

  it("ahead: a push to its upstream of the same name", () => {
    const s = branchSync(on({ name: "origin/main", ahead: 2, behind: 0 }))!;
    // Nothing known to pull: there, its count 0, still a pull (it fetches first).
    expect(s.pull).toMatchObject({ count: 0, title: "Pull from origin/main", disabledReason: undefined });
    expect(s.push).toEqual({
      count: 2,
      title: "Push 2 commits to origin/main",
      note: null,
      request: { op: "push", branch: "main", remote: "origin", to: null, force: false },
      disabledReason: undefined,
    });
  });

  it("diverged: both, the push saying git will refuse it until the pull", () => {
    const s = branchSync(on({ name: "origin/main", ahead: 2, behind: 3 }))!;
    expect(s.pull!.count).toBe(3);
    expect(s.push!.count).toBe(2);
    expect(s.push!.request).not.toBeNull();
    expect(s.push!.note).toBe("origin/main has 3 commits that main does not: git refuses the push until you pull them, or force push.");
  });

  it("an upstream of another name: the Push dialog, which names where the push goes", () => {
    const s = branchSync(on({ name: "origin/trunk", ahead: 1, behind: 0 }))!;
    expect(s.push!.request).toBeNull();
    expect(s.push!.title).toBe("Push 1 commit…");
    expect(s.push!.note).toBe("Its upstream, origin/trunk, has another name: choose where the push goes.");
  });

  it("the remote and branch as configured, never split out of the short name", () => {
    const remotes = { remotes: ["up", "up/stream"] };
    // stream/main on remote up reads up/stream/main, as main on up/stream would: another
    // name, so the Push dialog, and no push to main on up/stream.
    const other = branchSync(on({ name: "up/stream/main", remote: "up", branch: "stream/main", ahead: 1, behind: 0 }, remotes))!;
    expect(other.push!.request).toBeNull();
    expect(other.push!.title).toBe("Push 1 commit…");
    // main on remote up/stream: pushed there in one click.
    const same = branchSync(on({ name: "up/stream/main", remote: "up/stream", branch: "main", ahead: 1, behind: 0 }, remotes))!;
    expect(same.push!.request).toEqual({ op: "push", branch: "main", remote: "up/stream", to: null, force: false });
  });

  it("no upstream, or one on a remote it does not know (removed since), or not read: Publish, through the Push dialog", () => {
    for (const s of [
      branchSync(on(null))!,
      branchSync(on({ name: "gone/main", ahead: 1, behind: 0 }))!,
      branchSync(on({ name: "origin/main", remote: null, branch: null, ahead: 1, behind: 0 }))!,
    ]) {
      expect(s.upstream).toBeNull();
      expect(s.pull).toBeNull();
      expect(s.push).toBeNull();
      expect(s.publish).toEqual({ title: "Publish main to a remote…", disabledReason: undefined });
    }
  });

  it("an upstream that is a local branch: a pull, but nothing to push to", () => {
    const level = branchSync(on({ name: "develop", ahead: 2, behind: 0 }))!;
    expect(level.push).toBeNull();
    expect(level.pull!.count).toBe(0);
    const s = branchSync(on({ name: "develop", ahead: 2, behind: 1 }))!;
    expect(s.push).toBeNull();
    expect(s.pull!.title).toBe("Pull 1 commit from develop");
  });

  it("level: both there, quiet (counts 0), never gone", () => {
    const s = branchSync(on({ name: "origin/main", ahead: 0, behind: 0 }))!;
    expect(s.pull!.count).toBe(0);
    expect(s.push!.count).toBe(0);
    expect(s.push!.disabledReason).toMatch(/^Nothing to push/);
  });

  it("nothing: no remote, detached, unborn, or the worktrees not read yet", () => {
    expect(branchSync(on({ name: "origin/main", ahead: 1, behind: 1 }, { remotes: [] }))).toBeNull();
    expect(branchSync(on({ name: "origin/main", ahead: 1, behind: 1 }, DETACHED))).toBeNull();
    expect(branchSync(on({ name: "origin/main", ahead: 1, behind: 1 }, UNBORN))).toBeNull();
    expect(branchSync(snap())).toBeNull();
  });

  it("the active worktree's branch, not another worktree's", () => {
    const s = snap({
      activeWorktree: "/r.worktrees/feature-x",
      head: { branch: "feature/x", hash: HEAD_HASH },
      worktrees: [
        worktree({ path: "/r", branch: "main", upstream: up({ name: "origin/main", ahead: 0, behind: 5 }) }),
        worktree({ active: true, upstream: up({ name: "origin/feature/x", ahead: 3, behind: 4 }) }),
      ],
    });
    const sync = branchSync(s)!;
    expect(sync.branch).toBe("feature/x");
    expect(sync.pull!.count).toBe(4);
    expect(sync.pull!.request).toMatchObject({ branch: "feature/x", expectWorktree: "/r.worktrees/feature-x" });
    // HEAD read before the worktree list caught up with a switch: nothing, until they agree.
    expect(branchSync({ ...s, head: { branch: "other", hash: HEAD_HASH } })).toBeNull();
  });

  it("waits while an action runs; a pull also while git is stopped in a merge", () => {
    const running = branchSync(on({ name: "origin/main", ahead: 1, behind: 1 }, RUNNING))!;
    expect(running.pull!.disabledReason).toBe("Wait for Push main to origin to end");
    expect(running.push!.disabledReason).toBe("Wait for Push main to origin to end");
    const merging = branchSync(on({ name: "origin/main", ahead: 1, behind: 1 }, inProgress("merge")))!;
    expect(merging.pull!.disabledReason).toBe("A merge is in progress");
    expect(merging.push!.disabledReason).toBeUndefined();
    expect(branchSync(on(null, RUNNING))!.publish!.disabledReason).toBe("Wait for Push main to origin to end");
  });
});

describe("publishToGitHub", () => {
  it("offered with no remote at all and a branch checked out, unborn too", () => {
    const none = on(null, { remotes: [] });
    expect(publishToGitHub(none)).toEqual({ branch: "main", title: "Publish main to GitHub…", disabledReason: undefined });
    expect(publishToGitHub({ ...none, ...UNBORN, remotes: [] })).toMatchObject({ branch: "main" });
    expect(publishToGitHub({ ...none, ...RUNNING, remotes: [] })!.disabledReason).toMatch(/^Wait for /);
  });

  it("not with a remote, nor with HEAD detached", () => {
    expect(publishToGitHub(on(null))).toBeNull();
    expect(publishToGitHub({ ...on(null, { remotes: [] }), ...DETACHED, remotes: [] })).toBeNull();
  });
});
