import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileDiff } from "../types";

// Each file_diff request, answered when the test says.
const asked = vi.hoisted(() => [] as { args: unknown[]; resolve: (d: unknown) => void; reject: (e: unknown) => void }[]);
// Each diff_syntax request (a diff's colours), answered when the test says.
const coloursAsked = vi.hoisted(
  () => [] as { ticket: number; first: boolean; resolve: (c: { lines: string[]; done: boolean } | null) => void; reject: (e: unknown) => void }[],
);
vi.mock("../ipc", () => {
  class CoreError extends Error {}
  return {
    CoreError,
    api: {
      fileDiff: vi.fn((...args: unknown[]) => new Promise((resolve, reject) => asked.push({ args, resolve, reject }))),
      patchDiff: vi.fn((...args: unknown[]) => new Promise((resolve, reject) => asked.push({ args, resolve, reject }))),
      diffSyntax: vi.fn((ticket: number, first = false) => new Promise((resolve, reject) => coloursAsked.push({ ticket, first, resolve, reject }))),
      updateSettings: vi.fn(async (p: object) => p),
    },
  };
});
vi.mock("./app.svelte", () => ({ app: { settings: { diffWrap: false, diffSyntax: true } }, reportError: vi.fn() }));

import { api, CoreError } from "../ipc";
import { app, reportError } from "./app.svelte";
import {
  closeDiff,
  currentIn,
  diffSyntaxChanged,
  DiffState,
  diffOf,
  fileAt,
  followList,
  hoverDiffFile,
  loadDiff,
  openDiff,
  sameOrigin,
  setDiffWrap,
  sourceOf,
  stepDiff,
  type DiffOrigin,
} from "./diff.svelte";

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
  coloursAsked.length = 0;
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
    expect(asked[0].args).toEqual(["a", null, "M", "@@ -1 +1 @@\n-x\n+y", true, "diff-inbox"]);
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

describe("the syntax colours", () => {
  /** A text diff of `lines` ([kind, text]) whose colours wait under `ticket`. */
  const textDiff = (path: string, lines: [("add" | "del" | "context"), string][], ticket?: number): FileDiff => ({
    ...answer(path),
    body: {
      kind: "text",
      truncated: false,
      hunks: [
        {
          oldStart: 1,
          oldLines: 1,
          newStart: 1,
          newLines: 1,
          header: "",
          lines: lines.map(([kind, text], i) => ({ kind, text, old: kind === "add" ? null : i + 1, new: kind === "del" ? null : i + 1 })),
        },
      ],
    },
    ...(ticket !== undefined ? { syntax: ticket } : {}),
  });
  // Past the moment a file is shown before its colours are asked for.
  const flush = () => new Promise((r) => setTimeout(r, 70));

  it("come after the diff, for that diff only; an older file's colours are dropped", async () => {
    const s = new DiffState(7);
    openDiff(s, WT, [f("a.ts"), f("b.ts")], f("a.ts"));
    const a = textDiff("a.ts", [["add", "let a"]], 1);
    asked[0].resolve(a);
    await flush();
    expect(s.diff).toBe(a);
    expect(s.colours).toBeNull();
    expect(coloursAsked.map((c) => c.ticket)).toEqual([1]);
    // Another file before they come: its colours are its own.
    openDiff(s, WT, [f("a.ts"), f("b.ts")], f("b.ts"));
    coloursAsked[0].resolve({ lines: ["d3a2"], done: true });
    await flush();
    expect(s.colours).toBeNull();
    const b = textDiff("b.ts", [["add", "fn b"]], 2);
    asked[1].resolve(b);
    await flush();
    coloursAsked[1].resolve({ lines: ["d2a2"], done: true });
    await flush();
    expect(s.colours).toEqual({ diff: b, lines: ["d2a2"] });
  });

  it("none asked for without a ticket; a plain answer or a failure leaves the lines plain", async () => {
    const s = new DiffState(8);
    openDiff(s, WT, [f("a.txt")], f("a.txt"));
    asked[0].resolve(textDiff("a.txt", [["add", "x"]]));
    await flush();
    expect(coloursAsked).toHaveLength(0);
    void loadDiff(s, true);
    asked[1].resolve(textDiff("a.txt", [["add", "x"]], 3));
    await flush();
    coloursAsked[0].reject(new Error("gone"));
    await flush();
    expect(s.colours).toBeNull();
  });

  it("read again (the file changed), the lines whose text stayed keep their colours until the new ones come", async () => {
    const s = new DiffState(9);
    openDiff(s, WT, [f("a.rs")], f("a.rs"));
    const first = textDiff("a.rs", [["context", "fn a() {"], ["add", "let x = 1;"]], 4);
    asked[0].resolve(first);
    await flush();
    coloursAsked[0].resolve({ lines: ["d2a7", "d3a7"], done: true });
    await flush();
    void loadDiff(s, true);
    const again = textDiff("a.rs", [["context", "fn a() {"], ["add", "let y = 2;"], ["add", "let x = 1;"]], 5);
    asked[1].resolve(again);
    await flush();
    expect(s.colours).toEqual({ diff: again, lines: ["d2a7", "", "d3a7"], provisional: true });
    coloursAsked[1].resolve({ lines: ["d2a7", "d3a7", "d3a7"], done: true });
    await flush();
    expect(s.colours).toEqual({ diff: again, lines: ["d2a7", "d3a7", "d3a7"] });
  });

  it("the first rows' colours are laid first, then every row's; read again, the first rows go over what was carried", async () => {
    const s = new DiffState(11);
    openDiff(s, WT, [f("a.rs")], f("a.rs"));
    const d = textDiff("a.rs", [["context", "fn a() {"], ["add", "let x = 1;"], ["add", "let y = 2;"]], 7);
    asked[0].resolve(d);
    await flush();
    expect(coloursAsked[0].first).toBe(true);
    coloursAsked[0].resolve({ lines: ["d2a7"], done: false });
    await flush();
    expect(s.colours).toEqual({ diff: d, lines: ["d2a7"], partial: true, provisional: false });
    expect(coloursAsked[1].first).toBe(false);
    coloursAsked[1].resolve({ lines: ["d2a7", "d3a7", "d3a7"], done: true });
    await flush();
    expect(s.colours).toEqual({ diff: d, lines: ["d2a7", "d3a7", "d3a7"] });
    // Read again: the carried colours stay past the first rows until every row's come.
    void loadDiff(s, true);
    const again = textDiff("a.rs", [["context", "fn a() {"], ["add", "let x = 1;"], ["add", "let y = 2;"]], 8);
    asked[1].resolve(again);
    await flush();
    coloursAsked[2].resolve({ lines: ["d2a8"], done: false });
    await flush();
    expect(s.colours?.lines).toEqual(["d2a8", "d3a7", "d3a7"]);
    coloursAsked[3].resolve(null);
    await flush();
    expect(s.colours).toBeNull();
  });

  it("turned off, every view is plain at once; turned on, the files shown are read again", async () => {
    const s = diffOf(10);
    openDiff(s, WT, [f("a.rs")], f("a.rs"));
    const d = textDiff("a.rs", [["add", "fn a"]], 6);
    asked[0].resolve(d);
    await flush();
    coloursAsked[0].resolve({ lines: ["d2a2"], done: true });
    await flush();
    expect(s.colours).not.toBeNull();
    diffSyntaxChanged(false);
    expect(s.colours).toBeNull();
    expect(asked).toHaveLength(1);
    diffSyntaxChanged(true);
    expect(asked).toHaveLength(2);
    closeDiff(s);
  });
});

describe("colouring ahead", () => {
  const flushFor = (ms: number) => new Promise((r) => setTimeout(r, ms));

  it("a file the pointer rests on is read and coloured ahead, under a view of its own; showing a file first drops it", async () => {
    const s = new DiffState(20);
    hoverDiffFile(s, WT, f("a.ts"));
    await flushFor(130);
    expect(asked).toHaveLength(1);
    expect(asked[0].args[1]).toBe("diff-20-ahead");
    expect(asked[0].args[3]).toBe("a.ts");
    asked[0].resolve({ ...answer("a.ts"), syntax: 9 });
    await flushFor(5);
    expect(coloursAsked.map((c) => [c.ticket, c.first])).toEqual([[9, false]]);
    // Hovered, then shown before the pause ends: nothing ahead.
    hoverDiffFile(s, WT, f("b.ts"));
    openDiff(s, WT, [f("b.ts")], f("b.ts"));
    await flushFor(130);
    expect(asked.map((a) => a.args[1])).toEqual(["diff-20-ahead", "diff-20"]);
  });

  it("resting on a file, its neighbours are coloured ahead once its own colours are in", async () => {
    const s = new DiffState(21);
    const files = [f("a.ts"), f("b.ts"), f("c.ts")];
    openDiff(s, WT, files, f("b.ts"));
    asked[0].resolve({ ...answer("b.ts"), body: { kind: "text", truncated: false, hunks: [] }, syntax: 4 });
    await flushFor(70);
    coloursAsked[0].resolve({ lines: [], done: true });
    await flushFor(170);
    expect(asked.map((a) => [a.args[1], a.args[3]])).toEqual([
      ["diff-21", "b.ts"],
      ["diff-21-ahead", "c.ts"],
    ]);
    asked[1].resolve({ ...answer("c.ts"), syntax: 5 });
    await flushFor(5);
    coloursAsked[1].resolve(null);
    await flushFor(5);
    expect(asked.map((a) => a.args[3])).toEqual(["b.ts", "c.ts", "a.ts"]);
  });
});
