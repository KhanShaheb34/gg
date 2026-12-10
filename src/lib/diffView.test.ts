import { describe, expect, it } from "vitest";
import {
  changedPart,
  columns,
  copiedText,
  hunkFrom,
  noTextWords,
  pairsOf,
  pieceClass,
  drawnAsHtml,
  isSeparator,
  separated,
  piecesHtml,
  piecesOf,
  rowsOf,
  sizeWords,
  submoduleWords,
  tokensOf,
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
});

describe("syntax colours", () => {
  it("a line's tokens are read from the core's string, only when they cover the line exactly", () => {
    expect(tokensOf("d3a1b8", "let x // note")).toBeNull(); // 12 of 13
    expect(tokensOf("d3a1e1a3b5", "let 1 // note")).toEqual([
      { len: 3, cls: 3 },
      { len: 1, cls: 0 },
      { len: 1, cls: 4 },
      { len: 3, cls: 0 },
      { len: 5, cls: 1 },
    ]);
    // Plain, garbled or for another text: none.
    expect(tokensOf("", "x")).toBeNull();
    expect(tokensOf(undefined, "x")).toBeNull();
    expect(tokensOf("z1", "x")).toBeNull();
    expect(tokensOf("d", "x")).toBeNull();
    expect(tokensOf("d0a1", "x")).toBeNull();
    // Lengths in UTF-16 units, as the line's string counts them: an emoji is two.
    expect(tokensOf("c4", '"😀"')).toEqual([{ len: 4, cls: 2 }]);
  });

  it("pieces cut where tokens, the changed part and trailing whitespace start and end; their text is the line's", () => {
    const text = 'let s = "old";  ';
    const tokens = tokensOf("d3a3i1a1c5i1a2", text);
    expect(tokens).not.toBeNull();
    // The changed part cuts through the string token.
    const p = piecesOf(text, [10, 12], 14, tokens);
    expect(p.map((x) => x.text).join("")).toBe(text);
    expect(p).toEqual([
      { text: "let", syn: "keyword" },
      { text: " s " },
      { text: "=", syn: "punct" },
      { text: " " },
      { text: '"o', syn: "string" },
      { text: "ld", mark: "word", syn: "string" },
      { text: '"', syn: "string" },
      { text: ";", syn: "punct" },
      { text: "  ", mark: "ws" },
    ]);
    // Without tokens: as before, the marks alone.
    expect(piecesOf(text, [10, 12], 14, null)).toEqual([
      { text: 'let s = "o' },
      { text: "ld", mark: "word" },
      { text: '";' },
      { text: "  ", mark: "ws" },
    ]);
    // A changed part cut by tokens: its pieces say which they are, so only its ends are rounded.
    const cut = piecesOf(text, [8, 14], 14, tokens).filter((x) => x.mark === "word");
    expect(cut.map((x) => [x.text, x.cut])).toEqual([
      ['"old"', "start"],
      [";", "end"],
    ]);
    expect(piecesOf(text, [8, 14], 14, null).find((x) => x.mark === "word")?.cut).toBeUndefined();
    // A whole line, plain.
    expect(piecesOf("abc", null, 3, null)).toEqual([{ text: "abc" }]);
    // Tabs and a surrogate pair kept whole.
    const t = "\tx = '😀';";
    const pieces = piecesOf(t, null, t.length, tokensOf("a5c4i1", t));
    expect(pieces.map((x) => x.text)).toEqual(["\tx = ", "'😀'", ";"]);
  });

  it("each line row carries its place among the diff's lines, as the colours number them", () => {
    const d = diffOf([[line("context", "a", 1, 1), line("del", "b", 2, null)], [line("add", "c", null, 9)]]);
    const lis = rowsOf(d).rows.map((r) => (r.kind === "line" ? r.li : -1));
    expect(lis).toEqual([-1, 0, 1, -1, 2]);
  });
});

describe("a line's HTML", () => {
  it("is its pieces, escaped, each marked or coloured one a span of its classes; its text is the line's", () => {
    const text = 'if (a < b && c > "d") <x/>';
    const html = piecesHtml(piecesOf(text, [3, 9], text.length, tokensOf("d2a1i1a5c3a14", text)));
    const textOf = (h: string) => h.replace(/<[^>]+>/g, "").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
    expect(textOf(html)).toBe(text);
    expect(html).not.toContain("<x/>");
    expect(html).toContain('<span class="syn-keyword">if</span>');
    expect(html).toContain('<span class="word cut-start syn-punct">(</span>');
    expect(piecesHtml([{ text: "a & b" }])).toBe("a &amp; b");
    expect(pieceClass({ text: " ", mark: "ws" })).toBe("ws");
  });

  it("keeps a carriage return within a line a carriage return (the parser would make it a line feed)", () => {
    const text = "a\rb = \"c\r\"; \r";
    const html = piecesHtml(piecesOf(text, null, text.length, tokensOf("a6c4a3", text)));
    expect(html).not.toContain("\r");
    expect(html.match(/&#13;/g)).toHaveLength(3);
    expect(html).toContain('<span class="syn-string">&quot;c&#13;&quot;</span>');
  });

  it("leaves every other control character as it is: tab, form feed, bidi controls, C1", () => {
    const text = "\t\f\v\u202e\u2066\u200f\u0085\u001b\ufeff";
    expect(piecesHtml([{ text }])).toBe(text);
    expect(drawnAsHtml([{ text }])).toBe(true);
  });

  it("keeps a line or paragraph separator, in a box of its own so that no engine breaks the row at it", () => {
    const text = 'ls = "\u2028", ps = "\u2029";';
    const html = piecesHtml([{ text }]);
    expect(html).toBe('ls = &quot;<span class="sep">\u2028</span>&quot;, ps = &quot;<span class="sep">\u2029</span>&quot;;');
    // The text the parser gives back is the line's own.
    expect(html.replace(/<[^>]+>/g, "").replace(/&quot;/g, '"')).toBe(text);
    expect(drawnAsHtml([{ text }])).toBe(true);
  });

  it("gives a line drawn piece by piece its separators as parts of their own", () => {
    expect(separated("plain")).toEqual(["plain"]);
    expect(separated("a\u2028b\u2029")).toEqual(["a", "\u2028", "b", "\u2029"]);
    expect(separated("\u2028\u2028").every(isSeparator)).toBe(true);
    expect(separated("a\0\u2029b").join("")).toBe("a\0\u2029b");
    expect(isSeparator("a")).toBe(false);
  });

  it("is not used for a line with a NUL, which the parser drops", () => {
    expect(drawnAsHtml([{ text: "a" }, { text: "b\0c", syn: "string" }])).toBe(false);
    expect(drawnAsHtml([{ text: "a" }, { text: "b" }])).toBe(true);
  });
});
