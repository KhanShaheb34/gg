// Contrast of the themes' tokens, computed from app.css itself (WCAG 2 relative luminance,
// translucent fills laid over the surface they sit on, colour-mix in sRGB as the browser does):
// small text 4.5:1, a control's edge and the focus ring 3:1, in both themes.
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// Read as files: vitest hands a stylesheet imported in a test over empty.
const css = readFileSync(new URL("../app.css", import.meta.url), "utf8");
const labels = readFileSync(new URL("./graph/RefLabels.svelte", import.meta.url), "utf8");
const diffView = readFileSync(new URL("./components/DiffView.svelte", import.meta.url), "utf8");

type Rgba = [number, number, number, number];

/** The custom properties of the first rule whose selector list contains `selector`. */
function tokens(selector: string): Record<string, string> {
  const at = css.indexOf(selector);
  if (at < 0) throw new Error(`no ${selector} in app.css`);
  const body = css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at));
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/(--[\w-]+):\s*([^;]+);/g)) out[m[1]] = m[2].trim();
  return out;
}

const LIGHT = tokens(':root[data-theme="light"]');
const DARK = tokens(':root[data-theme="dark"]');

function parse(value: string): Rgba {
  const hex = /^#([0-9a-f]{6})$/i.exec(value);
  if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16) / 255).concat(1) as Rgba;
  const rgba = /^rgba?\(([^)]+)\)$/.exec(value);
  if (rgba) {
    const [r, g, b, a = "1"] = rgba[1].split(",").map((p) => p.trim());
    return [Number(r) / 255, Number(g) / 255, Number(b) / 255, Number(a)];
  }
  throw new Error(`cannot read ${value}`);
}

function color(theme: Record<string, string>, name: string): Rgba {
  const v = theme[name];
  if (v === undefined) throw new Error(`no ${name}`);
  return parse(v);
}

/** `top` laid over the opaque `under`. */
function over(top: Rgba, under: Rgba): Rgba {
  const a = top[3];
  return [0, 1, 2].map((i) => top[i] * a + under[i] * (1 - a)).concat(1) as Rgba;
}

/** color-mix(in srgb, `a` `p`, `b`), both opaque. */
const mix = (a: Rgba, p: number, b: Rgba): Rgba => [0, 1, 2].map((i) => a[i] * p + b[i] * (1 - p)).concat(1) as Rgba;
/** color-mix(in srgb, `a` `p`, transparent): `a` at alpha `p`. */
const tint = (a: Rgba, p: number): Rgba => [a[0], a[1], a[2], p];

function luminance([r, g, b]: Rgba): number {
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function ratio(a: Rgba, b: Rgba): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const THEMES = [
  ["light", LIGHT],
  ["dark", DARK],
] as const;

/** The surfaces text and controls sit on: the page, the chrome, a raised surface, a hovered and a selected row. */
function surfaces(t: Record<string, string>): Record<string, Rgba> {
  const bg = color(t, "--bg");
  return {
    bg,
    chrome: color(t, "--bg-chrome"),
    elevated: color(t, "--bg-elevated"),
    hover: over(color(t, "--bg-hover"), bg),
    selected: over(color(t, "--bg-selected"), bg),
  };
}

describe.each(THEMES)("the %s theme", (_name, t) => {
  const s = surfaces(t);

  it("a file's status letter reads at 4.5:1 on its own tint, on the page and on a hovered row", () => {
    for (const badge of ["--badge-success", "--badge-warning", "--badge-danger", "--badge-info"]) {
      const ink = color(t, badge);
      for (const under of [s.bg, s.hover]) {
        const fill = over(tint(ink, 0.13), under);
        expect(ratio(ink, fill), `${badge} on its tint`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("an unticked box, a radio and a field's edge stand at 3:1 from the field and the page", () => {
    const edge = color(t, "--control-border");
    for (const [what, under] of [
      ["field", color(t, "--field-bg")],
      ["page", s.bg],
      ["raised", s.elevated],
    ] as const) {
      expect(ratio(edge, under), `--control-border on ${what}`).toBeGreaterThanOrEqual(3);
    }
  });

  it("the focus rings stand at 3:1 from every surface", () => {
    for (const ring of ["--focus-ring", "--danger-focus-ring"]) {
      const c = color(t, ring);
      expect(c[3], `${ring} is opaque`).toBe(1);
      for (const [where, under] of Object.entries(s)) {
        expect(ratio(c, under), `${ring} on ${where}`).toBeGreaterThanOrEqual(3);
      }
    }
  });

  it("faint text reads at 4.5:1 on the page, the chrome, a raised surface and a selected row", () => {
    const faint = color(t, "--text-faint");
    for (const [where, under] of Object.entries(s)) {
      expect(ratio(faint, under), `--text-faint on ${where}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("muted text (a pull request row's comment count) reads at 4.5:1 on the page, a hovered and a selected row", () => {
    const muted = color(t, "--text-muted");
    for (const [where, under] of Object.entries(s)) {
      expect(ratio(muted, under), `--text-muted on ${where}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("a diff's text, line numbers and markers read at 4.5:1 on its tints, the changed part's too", () => {
    const text = color(t, "--text");
    const faint = color(t, "--text-faint");
    const muted = color(t, "--text-muted");
    const tinted = (name: string) => over(color(t, name), s.bg);
    // DiffView: a row's tint over the page; the changed part's tint over the row's.
    const add = tinted("--diff-add-bg");
    const del = tinted("--diff-del-bg");
    const addWord = over(color(t, "--diff-add-word"), add);
    const delWord = over(color(t, "--diff-del-word"), del);
    const hunk = tinted("--diff-hunk-bg");
    for (const [where, under] of [
      ["added", add],
      ["removed", del],
      ["added, changed part", addWord],
      ["removed, changed part", delWord],
    ] as const) {
      expect(ratio(text, under), `--text on ${where}`).toBeGreaterThanOrEqual(4.5);
    }
    for (const [where, under] of [
      ["added", add],
      ["removed", del],
      ["hunk", hunk],
    ] as const) {
      expect(ratio(faint, under), `--text-faint (numbers) on ${where}`).toBeGreaterThanOrEqual(4.5);
    }
    expect(ratio(muted, hunk), "--text-muted on a hunk's line").toBeGreaterThanOrEqual(4.5);
    expect(ratio(color(t, "--diff-add-mark"), add), "+ on an added line").toBeGreaterThanOrEqual(4.5);
    expect(ratio(color(t, "--diff-del-mark"), del), "− on a removed line").toBeGreaterThanOrEqual(4.5);
  });

  it("every syntax colour reads at 4.5:1 on the page, on the added and removed tints and on the changed part's", () => {
    const inks = Object.keys(t).filter((k) => k.startsWith("--syn-"));
    expect(inks.sort()).toEqual([
      "--syn-comment",
      "--syn-comment-changed",
      "--syn-function",
      "--syn-keyword",
      "--syn-number",
      "--syn-punct",
      "--syn-string",
      "--syn-type",
    ]);
    // DiffView: a row's tint over the page; the changed part's (and trailing whitespace's) tint over the row's.
    const add = over(color(t, "--diff-add-bg"), s.bg);
    const del = over(color(t, "--diff-del-bg"), s.bg);
    const lines: [string, Rgba][] = [
      ["the page (a context line)", s.bg],
      ["an added line", add],
      ["a removed line", del],
    ];
    const changed: [string, Rgba][] = [
      ["an added line's changed part", over(color(t, "--diff-add-word"), add)],
      ["a removed line's changed part", over(color(t, "--diff-del-word"), del)],
    ];
    for (const ink of inks) {
      const c = color(t, ink);
      expect(c[3], `${ink} is opaque`).toBe(1);
      // A comment in a changed part is drawn in its own stronger grey (DiffView's `.word.syn-comment`).
      const under = ink === "--syn-comment" ? lines : ink === "--syn-comment-changed" ? changed : [...lines, ...changed];
      for (const [where, bg] of under) expect(ratio(c, bg), `${ink} on ${where}`).toBeGreaterThanOrEqual(4.5);
    }
    // Comments are quieter than the code: nearer the page than the text and every other ink.
    const quiet = ratio(color(t, "--syn-comment"), s.bg);
    for (const ink of ["--text", "--syn-keyword", "--syn-string", "--syn-number", "--syn-type", "--syn-function", "--syn-punct"]) {
      expect(quiet, `comments quieter than ${ink}`).toBeLessThan(ratio(color(t, ink), s.bg));
    }
  });

  it("a branch label's name and its remote suffix read at 4.5:1 on the label's tint, in every lane colour", () => {
    const text = color(t, "--text");
    for (let lane = 0; lane <= 9; lane++) {
      const c = color(t, `--lane-${lane}`);
      // RefLabels: --ink is the lane 80% into the text; --tint the lane 13% (6% on a remote-only label) into the page.
      const ink = mix(c, 0.8, text);
      for (const p of [0.13, 0.06]) {
        expect(ratio(ink, mix(c, p, s.bg)), `lane ${lane} at ${p}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

describe("the remote suffix on a branch label", () => {
  it("is drawn at full strength (no opacity that would take it under 4.5:1)", () => {
    const rule = /\.remotes \{([^}]*)\}/.exec(labels)?.[1] ?? "";
    expect(rule).not.toMatch(/opacity/);
  });
});

describe("the diff view's syntax colours", () => {
  const rules = [...diffView.matchAll(/((?:\s*\.text :global\(\.[\w.-]*syn-[\w-]+\),?)+)\s*\{([^}]*)\}/g)];

  it("are a colour only (a row's size never changes when they come), each class drawn in one of the inks", () => {
    expect(rules.length).toBeGreaterThan(0);
    const drawn = new Set<string>();
    for (const [, selectors, body] of rules) {
      expect(body.trim(), selectors).toMatch(/^color: var\(--syn-[\w-]+\);$/);
      for (const m of selectors.matchAll(/syn-([\w-]+)/g)) drawn.add(m[1]);
    }
    for (const cls of ["comment", "keyword", "string", "number", "type", "function", "constant", "punct", "tag", "attr", "property", "escape", "regex", "heading", "markup"]) {
      expect(drawn.has(cls), cls).toBe(true);
    }
  });

  it("a comment in a changed part takes the stronger grey the contrast is checked with", () => {
    expect(diffView).toMatch(/\.text :global\(\.word\.syn-comment\) \{\s*color: var\(--syn-comment-changed\);/);
  });
});
