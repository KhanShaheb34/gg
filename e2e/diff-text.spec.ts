// A line's characters drawn as they are, coloured or plain, wrapped or not: a carriage return
// within a line (the HTML a row is drawn from would make it a line feed), a file of CR LF lines
// and one of mixed endings (the CR marked only where endings mix), a NUL (in a file git is told
// is text), and the other controls (tab, form feed, line and paragraph separators, bidi
// controls, C0 and C1): each row's text is the line's own, as text nodes draw it, on one line;
// a copy takes the same text.
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, makeRepo, openFolder, test, type RepoScript } from "./fixtures";

test.use({ viewport: { width: 1280, height: 800 } });

const body = (page: Page) => page.getByTestId("diff-body");

/** Each file: its text before, and after (uncommitted). Every line after is added. */
const FILES: Record<string, [string, string]> = {
  "mid.ts": [
    "export const gone = 0;\n",
    [
      'export const a = "one\rtwo";',
      "let b = 1;\r// a CR before a comment",
      'const t = "\t", f = "\f", v = "\v", e = "\u001b", c1 = "\u0085";',
      'const ls = " ", ps = " ";',
      'const bidi = "‮ evil ‬", iso = "⁦ x ⁩", rlm = "‏", bom = "﻿";',
      "",
    ].join("\n"),
  ],
  "crlf.ts": ["export const gone = 0;\r\n", 'export const a = 1;\r\nexport const b = "two";\r\n// three\r\n'],
  "mixed.ts": ["export const gone = 0;\n", 'export const a = 1;\r\nexport const b = "two";\n// three\r\nlet d = 4;\n'],
  // A line with a NUL is drawn another way (piece by piece): one with separators as well.
  "nul.ts": ["export const gone = 0;\n", 'export const z = "a\u0000b";\nexport const y = 2;\nconst both = "\u0000\u2028\u2029";\n'],
};

const repo: RepoScript = (git, write) => {
  git("init", "-q", "-b", "main");
  // The NUL file is text, as git is told.
  write(".gitattributes", "nul.ts diff\n");
  for (const [file, [before]] of Object.entries(FILES)) write(file, before);
  git("add", "-A");
  git("commit", "-q", "-m", "Start");
  for (const [file, [, after]] of Object.entries(FILES)) write(file, after);
};

/** The rows a file's diff should draw, as git gives its lines: "-" or "+" and the text (its CR at the end aside). */
const expected = (file: string) => {
  const [before, after] = FILES[file];
  const lines = (t: string) => t.split("\n").slice(0, -1).map((l) => l.replace(/\r$/, ""));
  return [...lines(before).map((l) => `-${l}`), ...lines(after).map((l) => `+${l}`)];
};

const drawn = (page: Page) =>
  body(page)
    .locator(".row:not(.hunk)")
    .evaluateAll((rows) =>
      rows.map((r) => {
        const cell = r.querySelector<HTMLElement>(".text")!;
        return {
          text: (r.classList.contains("add") ? "+" : r.classList.contains("del") ? "-" : " ") + (cell.textContent ?? ""),
          // On one line: one box for the cell, and the row no taller than the one line.
          boxes: cell.getClientRects().length,
          h: r.getBoundingClientRect().height,
          cr: r.classList.contains("cr"),
          // A separator character's box is its own alone: no bar, no room around it.
          styled: [...cell.querySelectorAll<HTMLElement>(".sep")].filter((s) => {
            const c = getComputedStyle(s);
            return c.marginLeft !== "0px" || c.marginRight !== "0px" || c.backgroundColor !== "rgba(0, 0, 0, 0)";
          }).length,
        };
      }),
    );

const copied = (page: Page) =>
  page.evaluate(() => {
    let got = "";
    const take = (e: ClipboardEvent) => (got = e.clipboardData?.getData("text/plain") ?? "");
    document.addEventListener("copy", take);
    document.execCommand("copy");
    document.removeEventListener("copy", take);
    return got;
  });

/** Selects row `row`'s text cell whole, from its first character to its last. */
const selectRow = (page: Page, row: number) =>
  body(page).evaluate((el, i) => {
    const cell = el.querySelectorAll<HTMLElement>(".row:not(.hunk) .text")[i];
    const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
    const nodes: Text[] = [];
    while (walk.nextNode()) nodes.push(walk.currentNode as Text);
    const last = nodes[nodes.length - 1];
    window.getSelection()!.setBaseAndExtent(nodes[0], 0, last, last.length);
  }, row);

for (const coloured of [true, false]) {
  for (const wrap of [false, true]) {
    test(`a line's characters are drawn as they are, on one line, and copied as they are (${coloured ? "coloured" : "plain"}${wrap ? ", wrapped" : ""})`, async ({ gg }) => {
      const { page } = gg;
      // Plain: the core's colours never come.
      if (!coloured) {
        await page.route("**/invoke", (route) =>
          (route.request().postData() ?? "").includes('"cmd":"diff_syntax"') ? route.fulfill({ json: { ok: null } }) : route.fallback(),
        );
      }
      const dir = makeRepo("text", repo, path.join(gg.home, "more"));
      await page.goto("/");
      page.once("dialog", (dialog) => dialog.accept(dir));
      await openFolder(page);
      await expect(page.getByRole("grid", { name: "Commits" }).locator('[data-index="0"] .subject')).not.toBeEmpty();
      await page.keyboard.press("ControlOrMeta+k");
      let first = true;
      for (const file of Object.keys(FILES)) {
        await page.getByTestId("commit-files").locator(`[role="option"][data-path="${file}"] .path`).click();
        await expect(page.getByTestId("diff-view")).toHaveAttribute("data-path", file);
        await body(page).locator(".row:not(.hunk)").first().waitFor();
        if (first && wrap) {
          await page.getByTestId("diff-wrap").click();
          await expect(page.getByTestId("diff-wrap")).toHaveAttribute("aria-pressed", "true");
        }
        first = false;
        if (coloured) await expect(body(page).locator("[class*='syn-']").first()).toBeVisible();
        else await page.waitForTimeout(150);
        const rows = await drawn(page);
        expect(rows.map((r) => r.text), file).toEqual(expected(file));
        const height = rows[0].h;
        for (const r of rows) {
          expect(r.boxes, `${file}: ${JSON.stringify(r.text)} on one line`).toBe(1);
          expect(r.h, `${file}: ${JSON.stringify(r.text)} one row high`).toBe(height);
          expect(r.styled, `${file}: ${JSON.stringify(r.text)} separators drawn bare`).toBe(0);
        }
        // The CR is marked only where changed lines' endings mix.
        const crs = rows.filter((r) => r.cr).length;
        expect(crs, file).toBe(file === "mixed.ts" ? 2 : 0);
        // A copy takes the lines' own text: one row selected whole, and every line (⌘A).
        await selectRow(page, 1);
        expect(await copied(page), file).toBe(expected(file)[1].slice(1));
        await body(page).focus();
        await page.keyboard.press("ControlOrMeta+a");
        expect(await copied(page), file).toBe(
          expected(file)
            .map((l) => l.slice(1))
            .join("\n"),
        );
      }
    });
  }
}
