import { describe, expect, it } from "vitest";
import {
  afterGone,
  changedPart,
  columns,
  copiedText,
  hunkFrom,
  noTextWords,
  pairsOf,
  rowsOf,
  sizeWords,
  submoduleWords,
  trailingSpaceAt,
  wrappedLines,
} from "./diffView";
import type { DiffLine, FileDiff } from "./types";

const line = (kind: DiffLine["kind"], text: string, old: number | null = null, now: number | null = null, cr = false): DiffLine => ({
  kind,
  old,
  new: now,
  text,
  ...(cr ? { cr } : {}),
});

function diffOf(lines: DiffLine[][], over: Partial<FileDiff> = {}): FileDiff {
  return {
    path: "src/a.ts",
    oldPath: null,
    status: "M",
    oldMode: "100644",
    newMode: "100644",
    similarity: null,
    additions: 0,
    deletions: 0,
    conflicted: false,
    body: {
      kind: "text",
      truncated: false,
      hunks: lines.map((l, i) => ({ oldStart: 1 + i * 100, oldLines: l.length, newStart: 1 + i * 100, newLines: l.length, header: "", lines: l })),
    },
    ...over,
  };
}

describe("rowsOf", () => {
  it("lays a diff out as each hunk's header and its lines, with the widths its layout needs", () => {
    const d = diffOf([
      [line("context", "a", 1, 1), line("del", "b", 2, null), line("add", "B", null, 2)],
      [line("add", "\tx", null, 1234), line("note", "No newline at end of file")],
    ]);
    const r = rowsOf(d);
    expect(r.rows.map((x) => (x.kind === "hunk" ? "@" : x.line.kind[0]))).toEqual(["@", "c", "d", "a", "@", "a", "n"]);
    expect(r.hunks).toEqual([0, 4]);
    expect(r.oldDigits).toBe(3);
    expect(r.newDigits).toBe(3);
    expect(r.maxCols).toBe(25); // the note, the widest
    expect(r.crMixed).toBe(false);
  });

  it("knows when changed lines mix CR LF and LF", () => {
    const r = rowsOf(diffOf([[line("del", "a", 1, null, true), line("add", "a", null, 1)]]));
    expect(r.crMixed).toBe(true);
    expect(rowsOf(diffOf([[line("del", "a", 1, null, true), line("add", "b", null, 1, true)]])).crMixed).toBe(false);
  });

  it("is empty for no diff or one without lines", () => {
    expect(rowsOf(null).rows).toEqual([]);
    expect(rowsOf({ ...diffOf([]), body: { kind: "binary" } }).rows).toEqual([]);
  });
});

describe("columns and wrapping", () => {
  it("counts tabs to their stops and wide characters as two", () => {
    expect(columns("abc")).toBe(3);
    expect(columns("\tx")).toBe(5);
    expect(columns("ab\tx")).toBe(5);
    expect(columns("日本")).toBe(4);
    expect(columns("é")).toBe(1);
    expect(columns("👍")).toBe(2);
  });

  it("wraps a line into as many lines as its columns need", () => {
    expect(wrappedLines("", 10)).toBe(1);
    expect(wrappedLines("x".repeat(10), 10)).toBe(1);
    expect(wrappedLines("x".repeat(11), 10)).toBe(2);
    expect(wrappedLines("x".repeat(100), 0)).toBe(1);
  });
});

describe("changedPart", () => {
  it("marks what changed between a line and the one that replaced it", () => {
    expect(changedPart("const total = sum(a);", "const total = sum(b);")).toEqual({ start: 18, delEnd: 19, addEnd: 19 });
    expect(changedPart("let x = 1;", "let x = 10;")).toEqual({ start: 9, delEnd: 9, addEnd: 10 });
  });

  it("marks nothing when the lines are not alike, the same, or very long", () => {
    expect(changedPart("alpha beta gamma", "something else entirely")).toBeNull();
    expect(changedPart("same", "same")).toBeNull();
    expect(changedPart("a".repeat(3000), "b" + "a".repeat(2999))).toBeNull();
  });

  it("never cuts a character in two", () => {
    // 😀 and 😃 share their high surrogate.
    const part = changedPart("smile 😀 now", "smile 😃 now");
    expect(part).not.toBeNull();
    expect("smile 😀 now".slice(part!.start, part!.delEnd)).toBe("😀");
  });
});

describe("pairsOf", () => {
  it("pairs each run of removed lines with the added lines after it, in order", () => {
    const r = rowsOf(
      diffOf([[line("del", "a", 1), line("del", "b", 2), line("add", "A", null, 1), line("context", "c", 3, 2), line("add", "x", null, 3)]]),
    ).rows;
    const p = pairsOf(r);
    expect(p.get(1)).toBe(3);
    expect(p.get(3)).toBe(1);
    expect(p.has(2)).toBe(false);
    expect(p.has(5)).toBe(false);
  });
});

describe("copiedText", () => {
  const rows = rowsOf(
    diffOf([[line("context", "one", 1, 1), line("del", "two", 2), line("add", "TWO", null, 2), line("note", "No newline at end of file")]]),
  ).rows;

  it("copies the lines' own text, without numbers, markers, hunk headers or notes", () => {
    expect(copiedText(rows, 0, 0, rows.length - 1, null)).toBe("one\ntwo\nTWO");
  });

  it("starts and ends where the selection does, in either direction", () => {
    expect(copiedText(rows, 1, 1, 2, 2)).toBe("ne\ntw");
    expect(copiedText(rows, 3, 1, 1, 1)).toBe("ne\ntwo\nT");
    expect(copiedText(rows, 2, 1, 2, 3)).toBe("wo");
  });
});

describe("hunkFrom", () => {
  it("goes to the next hunk below the top row, or the one above it", () => {
    const hunks = [0, 10, 30];
    expect(hunkFrom(hunks, 0, 1)).toBe(10);
    expect(hunkFrom(hunks, 12, 1)).toBe(30);
    expect(hunkFrom(hunks, 30, 1)).toBeNull();
    expect(hunkFrom(hunks, 12, -1)).toBe(10);
    expect(hunkFrom(hunks, 10, -1)).toBe(0);
    expect(hunkFrom(hunks, 0, -1)).toBeNull();
  });
});

describe("words", () => {
  it("says a size as people read it", () => {
    expect(sizeWords(1)).toBe("1 byte");
    expect(sizeWords(812)).toBe("812 bytes");
    expect(sizeWords(48 * 1024)).toBe("48 KB");
    expect(sizeWords(2.4 * 1024 * 1024)).toBe("2.4 MB");
  });

  it("says what changed when no line did", () => {
    const d = diffOf([]);
    expect(noTextWords({ ...d, status: "R", similarity: 100 })).toBe("Renamed; no line changed.");
    expect(noTextWords({ ...d, status: "M", oldMode: "100644", newMode: "100755" })).toBe(
      "No line changed: it became executable (mode 100644 to 100755).",
    );
    expect(noTextWords({ ...d, status: "A" })).toBe("An empty file.");
    expect(noTextWords({ ...d, status: "?" })).toBe("An empty file.");
    expect(noTextWords({ ...d, status: "D" })).toBe("An empty file, deleted.");
  });

  it("says a submodule's move by its short commits", () => {
    expect(submoduleWords("a".repeat(40), "b".repeat(40))).toBe("Submodule moved from aaaaaaa to bbbbbbb.");
    expect(submoduleWords(null, "c".repeat(40))).toBe("Submodule added at ccccccc.");
    expect(submoduleWords("d".repeat(40), null)).toBe("Submodule removed (it was at ddddddd).");
    expect(submoduleWords(null, null)).toMatch(/Another repository/);
  });

  it("finds where trailing whitespace starts", () => {
    expect(trailingSpaceAt("x = 1  ")).toBe(5);
    expect(trailingSpaceAt("x\t")).toBe(1);
    expect(trailingSpaceAt("x")).toBe(1);
    expect(trailingSpaceAt("   ")).toBe(0);
  });

  it("finds the file in the place of one that went", () => {
    const files = [{ path: "a" }, { path: "c" }];
    expect(afterGone(files, 1)).toEqual({ path: "c" });
    expect(afterGone(files, 5)).toEqual({ path: "c" });
    expect(afterGone([], 0)).toBeNull();
  });
});
