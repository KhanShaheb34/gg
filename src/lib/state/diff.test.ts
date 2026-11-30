import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileDiff } from "../types";

// Each file_diff request, answered when the test says.
const asked = vi.hoisted(() => [] as { args: unknown[]; resolve: (d: unknown) => void; reject: (e: unknown) => void }[]);
vi.mock("../ipc", () => {
  class CoreError extends Error {}
  return {
    CoreError,
    api: {
      fileDiff: vi.fn((...args: unknown[]) => new Promise((resolve, reject) => asked.push({ args, resolve, reject }))),
      patchDiff: vi.fn((...args: unknown[]) => new Promise((resolve, reject) => asked.push({ args, resolve, reject }))),
      updateSettings: vi.fn(async (p: object) => p),
    },
  };
});
vi.mock("./app.svelte", () => ({ app: { settings: { diffWrap: false } }, reportError: vi.fn() }));

import { api, CoreError } from "../ipc";
import { app, reportError } from "./app.svelte";
import { closeDiff, currentIn, DiffState, fileAt, followList, openDiff, sameOrigin, setDiffWrap, sourceOf, stepDiff, type DiffOrigin } from "./diff.svelte";

const WT: DiffOrigin = { kind: "worktree", worktree: "/r" };
const f = (path: string, status: FileDiff["status"] = "M") => ({ path, oldPath: null, status });
const answer = (path: string): FileDiff => ({
  path,
  oldPath: null,
  status: "M",
  oldMode: null,
  newMode: null,
  similarity: null,
  additions: 1,
  deletions: 0,
  conflicted: false,
  body: { kind: "unchanged" },
});

beforeEach(() => {
  asked.length = 0;
});

describe("the diff view's state", () => {
  it("asks the core for the file shown, by the list it came from, and keeps only the newest answer", async () => {
    const s = new DiffState(3);
    openDiff(s, WT, [f("a"), f("b"), f("n", "?")], f("a"));
    expect(asked[0].args).toEqual([3, "diff-3", { kind: "worktree", worktree: "/r" }, "a", null, false]);
    openDiff(s, WT, [f("a"), f("b"), f("n", "?")], f("n", "?"));
    expect(asked[1].args[2]).toEqual({ kind: "worktree", worktree: "/r", untracked: true });
    asked[1].resolve(answer("n"));
    asked[0].resolve(answer("a"));
    await Promise.resolve();
    await Promise.resolve();
    expect(s.diff?.path).toBe("n");
    expect(s.loading).toBe(false);
  });

  it("a request a newer one stopped says nothing; another failure is said", async () => {
    const s = new DiffState(1);
    openDiff(s, WT, [f("a")], f("a"));
    asked[0].reject(new (CoreError as unknown as new (m: string) => Error)("Stopped."));
    await new Promise((r) => setTimeout(r));
    expect(s.error).toBeNull();
    openDiff(s, WT, [f("b")], f("b"));
    asked[1].reject(new Error("fatal: bad object"));
    await new Promise((r) => setTimeout(r));
    expect(s.error).toBe("fatal: bad object");
  });

  it("walks its list, and knows the current row of the list it came from only", () => {
    const s = new DiffState(1);
    openDiff(s, WT, [f("a"), f("b")], f("a"));
    expect(fileAt(s, -1)).toBeNull();
    expect(stepDiff(s, 1)).toBe(true);
    expect(s.file?.path).toBe("b");
    expect(stepDiff(s, 1)).toBe(false);
    expect(currentIn(s, WT)).toBe("b");
    expect(currentIn(s, { kind: "worktree", worktree: "/other" })).toBeNull();
    closeDiff(s);
    expect(s.open).toBe(false);
    expect(currentIn(s, WT)).toBeNull();
  });

  it("follows its list: a file gone gives way to the one in its place, else the one before; none left, it is read again", () => {
    const s = new DiffState(1);
    openDiff(s, WT, [f("a"), f("b"), f("c")], f("b"));
    followList(s, WT, [f("a"), f("c")]);
    expect(s.file?.path).toBe("c");
    followList(s, WT, [f("a")]);
    expect(s.file?.path).toBe("a");
    const before = asked.length;
    followList(s, WT, []);
    expect(s.file?.path).toBe("a");
    expect(asked.length).toBe(before + 1);
    // Another list's change is not its own.
    followList(s, { kind: "worktree", worktree: "/other" }, [f("z")]);
    expect(s.file?.path).toBe("a");
  });

  it("compares a commit with its first parent (a root with nothing), a branch's range as given, a pull request's from its lines", () => {
    expect(sourceOf({ kind: "commit", commit: "c", parents: ["p1", "p2"] }, f("a"))).toEqual({ kind: "commits", from: "p1", to: "c" });
    expect(sourceOf({ kind: "commit", commit: "c", parents: [] }, f("a"))).toEqual({ kind: "commits", from: null, to: "c" });
    expect(sourceOf({ kind: "branch", worktree: "/r", from: "m", to: "h" }, f("a"))).toEqual({ kind: "commits", from: "m", to: "h" });
    expect(sourceOf({ kind: "pr", key: "k" }, f("a"))).toBeNull();
    expect(sameOrigin({ kind: "pr", key: "k" }, { kind: "pr", key: "k" })).toBe(true);
    expect(sameOrigin({ kind: "pr", key: "k" }, WT)).toBe(false);
  });

  it("the last untracked file gone from its list is read again as a tracked one, never from the disk", () => {
    const s = new DiffState(1);
    openDiff(s, WT, [f("n", "?")], f("n", "?"));
    followList(s, WT, []);
    const last = asked[asked.length - 1];
    expect(last.args[2]).toEqual({ kind: "worktree", worktree: "/r" });
    expect(s.file?.status).toBe("M");
  });

  it("a pull request's list read again: new lines for the file shown are read again; none left, the view closes", async () => {
    const PR: DiffOrigin = { kind: "pr", key: "o/r#1" };
    const p = (path: string, patch: string | null, linesChanged = true) => ({ ...f(path), patch, linesChanged });
    const s = new DiffState(null);
    openDiff(s, PR, [p("a", "@@ -1 +1 @@\n-x\n+y"), p("b", null)], p("a", "@@ -1 +1 @@\n-x\n+y"));
    expect(asked[0].args).toEqual(["a", null, "M", "@@ -1 +1 @@\n-x\n+y", true]);
    // The same lines: nothing read.
    followList(s, PR, [p("a", "@@ -1 +1 @@\n-x\n+y"), p("b", null)]);
    expect(asked.length).toBe(1);
    followList(s, PR, [p("a", "@@ -1 +1 @@\n-x\n+z"), p("b", null)]);
    expect(asked.length).toBe(2);
    expect(asked[1].args[3]).toBe("@@ -1 +1 @@\n-x\n+z");
    followList(s, PR, []);
    expect(s.open).toBe(false);
  });
});

describe("the wrap setting", () => {
  it("keeps only the newest request's answer, saved or failed", async () => {
    const answers: { on: boolean; resolve: (v: unknown) => void; reject: (e: unknown) => void }[] = [];
    vi.mocked(api.updateSettings).mockImplementation(
      (p: { diffWrap?: boolean }) => new Promise((resolve, reject) => answers.push({ on: p.diffWrap!, resolve, reject })) as never,
    );
    app.settings.diffWrap = false;
    const first = setDiffWrap(true);
    const second = setDiffWrap(false);
    // The newer answers first, the older last: the older changes nothing.
    answers[1].resolve({ diffWrap: false });
    await second;
    answers[0].resolve({ diffWrap: true });
    await first;
    expect(app.settings.diffWrap).toBe(false);
    // An older failure answering last puts nothing back.
    const third = setDiffWrap(true);
    const fourth = setDiffWrap(false);
    answers[3].resolve({ diffWrap: false });
    await fourth;
    answers[2].reject(new Error("disk full"));
    await third;
    expect(app.settings.diffWrap).toBe(false);
    expect(reportError).not.toHaveBeenCalled();
    // The newest failing: back to what was saved, and said.
    const fifth = setDiffWrap(true);
    answers[4].reject(new Error("disk full"));
    await fifth;
    expect(app.settings.diffWrap).toBe(false);
    expect(reportError).toHaveBeenCalledOnce();
  });
});
