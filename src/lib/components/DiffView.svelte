<!--
  One file's changes, read-only, where the graph is (or a pull request's page is): a header
  with the file (its status letter, its path cut in the middle, a rename as old → new), the
  lines added and removed, previous and next file of the list it came from, Copy path, Open in
  editor, Wrap and Close; under it the unified diff. Each line: its number before and after in
  two gutters, a + or − (never the colour alone), its text in the monospace font, tabs at four
  columns; added and removed lines tinted, the part of a line that changed (against the line
  that replaced it) marked more strongly when the two are alike, trailing whitespace on a
  changed line marked, a CR shown where changed lines mix CR LF and LF. Hunks are quiet
  separators with the function git names. Code is coloured by its syntax (the core works the
  colours out after the diff, and they are laid over its lines when they come: nothing moves),
  unless the setting is off.

  Only the rows in view are drawn (and the two ends of a selection), so 50,000 lines scroll as
  30 do. Without wrapping each row is one line tall and the text scrolls sideways under the
  gutters; with it, a row's height is worked out from its columns in the monospace font, then
  measured once drawn. Text can be selected; a copy (⌘C, or the whole file after ⌘A) is the
  lines' own text, without numbers or markers.

  Keys: Escape closes (the focus goes back to the list it came from), [ and ] the previous and
  next file, n and p the next and previous hunk. Its states each say what they are in plain
  words: reading (only once it takes a moment), binary, too large (with its size and Show
  anyway), no line changed, a submodule, has conflicts, could not be read (Retry), no changes
  now or gone (Close).
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import { copyText } from "../copied";
  import {
    changedPart,
    copiedText,
    drawnAsHtml,
    isSeparator,
    hunkFrom,
    noTextWords,
    pairsOf,
    pieceClass,
    piecesHtml,
    separated,
    piecesOf,
    rowsOf,
    sizeWords,
    submoduleWords,
    tokensOf,
    trailingSpaceAt,
    wrappedLines,
    type Piece,
  } from "../diffView";
  import { groupDigits, visibleText } from "../format";
  import { isMac } from "../platform";
  import { app } from "../state/app.svelte";
  import {
    closeDiff,
    fileAt,
    listOf,
    loadDiff,
    setDiffWrap,
    showAnyway,
    stepDiff,
    type DiffState,
  } from "../state/diff.svelte";
  import { openInEditor } from "../state/editor";
  import { overlays } from "../state/overlays.svelte";
  import { findRepoView } from "../state/repo.svelte";
  import MiddleText from "./MiddleText.svelte";

  type Props = {
    state: DiffState;
    /** Where the focus goes when the list it came from is not there: the graph, the page. */
    fallbackFocus?: () => void;
  };
  let { state: ds, fallbackFocus }: Props = $props();

  /** Height of one line, px (the text's line height). */
  const ROW_H = 20;
  /** Rows drawn beyond each edge of the view. */
  const OVERSCAN = 12;

  const file = $derived(ds.file);
  const diff = $derived(ds.diff);
  const wrap = $derived(app.settings.diffWrap);
  const origin = $derived(ds.origin);
  const repoId = $derived(ds.host);
  const mac = isMac();

  // --- What is shown ------------------------------------------------------------------------

  /** Reading has taken a moment: only then is it said (a quick answer does not flash). */
  let slow = $state(false);
  $effect(() => {
    if (diff || ds.error !== null) {
      slow = false;
      return;
    }
    const timer = setTimeout(() => (slow = true), 150);
    return () => clearTimeout(timer);
  });

  const data = $derived(rowsOf(diff));
  const rows = $derived(data.rows);
  const pairs = $derived(pairsOf(rows));
  const body = $derived(diff?.body ?? null);
  const isText = $derived(body?.kind === "text" && rows.length > 0);
  const prev = $derived(fileAt(ds, -1));
  const next = $derived(fileAt(ds, 1));
  const merge = $derived(origin?.kind === "commit" && origin.parents.length > 1);

  const STATUS_NAMES: Record<string, string> = {
    M: "Modified",
    A: "Added",
    D: "Deleted",
    R: "Renamed",
    C: "Copied",
    T: "Type changed",
    U: "Conflicted",
    "?": "New, untracked",
  };

  /** "src/a.ts" → keep the file name: the characters after the last "/". */
  const keepOf = (p: string) => Math.min(48, p.length - p.lastIndexOf("/"));

  /** Why the file cannot be opened in the editor from here, or null. */
  const editorWhy = $derived.by((): string | null => {
    if (!file || !origin) return null;
    if (repoId === null || origin.kind === "pr") return "A pull request's file: open it from its repository";
    if (file.status === "D") return "Deleted: it is not in the worktree";
    const view = findRepoView(repoId);
    if (!view) return "Its repository is not open in gg";
    if (origin.kind === "worktree" && origin.worktree !== view.snapshot.activeWorktree) return "Make this worktree active to open its files";
    return null;
  });

  // --- Layout: rows in view ------------------------------------------------------------------

  let scroller: HTMLDivElement | undefined = $state();
  let probe: HTMLSpanElement | undefined = $state();
  let top = $state(0);
  let viewH = $state(0);
  let viewW = $state(0);
  /** Width of one column of the monospace font, px. */
  let charW = $state(7.2);

  $effect(() => {
    if (!probe) return;
    const measure = () => {
      const w = probe!.getBoundingClientRect().width / 64;
      if (w > 0) charW = w;
    };
    measure();
    void document.fonts?.ready.then(measure);
  });

  /** Width of the gutters (two numbers and the marker), px: as the stylesheet draws them. */
  const gutterW = $derived((data.oldDigits + data.newDigits) * charW + 2 * 16 + 18);
  /** Columns a wrapped line holds. */
  const perLine = $derived(Math.max(8, Math.floor((viewW - gutterW - 16) / charW)));

  /** Heights measured once drawn (wrapped rows whose estimate was off), by row. */
  let measured = $state.raw(new Map<number, number>());
  $effect.pre(() => {
    void rows;
    void wrap;
    void perLine;
    untrack(() => (measured = new Map()));
  });

  /** Each row's top, and the whole height. */
  const layout = $derived.by(() => {
    const n = rows.length;
    const tops = new Float64Array(n + 1);
    for (let i = 0; i < n; i++) {
      const r = rows[i];
      const h = measured.get(i) ?? (wrap && r.kind === "line" ? wrappedLines(r.line.text, perLine) * ROW_H : ROW_H);
      tops[i + 1] = tops[i] + h;
    }
    return { tops, total: tops[n] };
  });

  /** The row at height `y`. */
  function rowAt(y: number): number {
    const { tops } = layout;
    let lo = 0;
    let hi = rows.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (tops[mid] <= y) lo = mid;
      else hi = mid - 1;
    }
    return Math.max(0, lo);
  }

  /** Rows kept drawn while out of view: the ends of a selection, so it lasts. */
  let pinned = $state.raw<number[]>([]);
  /** ⌘A in the lines: every line is what a copy takes (drawn as selected). */
  let allSelected = $state(false);
  const drawn = $derived.by(() => {
    if (!isText) return [];
    const first = Math.max(0, rowAt(top) - OVERSCAN);
    const last = Math.min(rows.length, rowAt(top + viewH) + 1 + OVERSCAN);
    const out: number[] = [];
    for (let i = first; i < last; i++) out.push(i);
    for (const p of pinned) if (p < first || p >= last) if (p < rows.length) out.push(p);
    return out.sort((a, b) => a - b);
  });

  // Wrapped rows are measured once drawn: an estimate that was off is corrected, rows above
  // the view moving it by as much, so what is read stays put.
  $effect(() => {
    void drawn;
    if (!wrap || !scroller) return;
    const els = scroller.querySelectorAll<HTMLElement>("[data-row]");
    let changed: Map<number, number> | null = null;
    let above = 0;
    const firstShown = rowAt(top);
    for (const el of els) {
      const i = Number(el.dataset.row);
      const h = el.offsetHeight;
      const was = layout.tops[i + 1] - layout.tops[i];
      if (h > 0 && Math.abs(h - was) > 0.5) {
        changed ??= new Map(measured);
        changed.set(i, h);
        if (i < firstShown) above += h - was;
      }
    }
    if (changed) {
      measured = changed;
      if (above !== 0) scroller.scrollTop += above;
    }
  });

  // Another file: from its top. The same file read again: where it was (the line at the top
  // stays at the top, by its number after).
  let anchor: { file: number; line: number | null; side: "old" | "new"; offset: number } | null = null;
  $effect.pre(() => {
    void ds.shown;
    untrack(() => {
      anchor = null;
      // A selection was of the other file's lines: none carries over (⌘A, its kept ends).
      allSelected = false;
      pinned = [];
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && scroller?.contains(sel.anchorNode)) sel.removeAllRanges();
      if (scroller) {
        scroller.scrollTop = 0;
        scroller.scrollLeft = 0;
      }
      top = 0;
    });
  });
  $effect.pre(() => {
    const now = rows;
    untrack(() => {
      if (!anchor || anchor.file !== ds.shown || anchor.line === null || !scroller) return;
      // Found by the same side's number as kept: a removed line has only its old one.
      const want = anchor.line;
      const side = anchor.side;
      let best = -1;
      for (let i = 0; i < now.length; i++) {
        const r = now[i];
        const n = r.kind === "line" ? r.line[side] : null;
        if (n === null) continue;
        if (n > want) break;
        best = i;
      }
      if (best >= 0) {
        const at = anchor.offset;
        void tick().then(() => {
          if (scroller) scroller.scrollTop = layout.tops[best] + at;
        });
      }
    });
  });

  function onScroll() {
    if (!scroller) return;
    top = scroller.scrollTop;
    const i = rowAt(top);
    const r = rows[i];
    const line = r?.kind === "line" ? r.line : null;
    anchor = {
      file: ds.shown,
      line: line ? (line.new ?? line.old) : null,
      side: line && line.new === null ? "old" : "new",
      offset: top - layout.tops[i],
    };
  }

  // --- A row's text: syntax colours, the changed part, trailing whitespace ------------------

  /** Each line's syntax tokens, when they are this diff's and the setting is on (null: plain). */
  const colours = $derived(app.settings.diffSyntax && ds.colours !== null && ds.colours.diff === diff ? ds.colours.lines : null);

  /** Row `i`'s text in pieces: its syntax colours, what changed against its pair and trailing whitespace marked. */
  function segments(i: number): Piece[] {
    const r = rows[i];
    if (r.kind !== "line") return [];
    const text = r.line.text;
    const tokens = colours !== null && r.line.kind !== "note" ? tokensOf(colours[r.li], text) : null;
    if (r.line.kind !== "add" && r.line.kind !== "del") return tokens ? piecesOf(text, null, text.length, tokens) : [{ text }];
    let word: [number, number] | null = null;
    const partner = pairs.get(i);
    if (partner !== undefined) {
      const other = rows[partner];
      if (other.kind === "line") {
        const part = r.line.kind === "del" ? changedPart(text, other.line.text) : changedPart(other.line.text, text);
        if (part) {
          const end = r.line.kind === "del" ? part.delEnd : part.addEnd;
          if (end > part.start) word = [part.start, end];
        }
      }
    }
    return piecesOf(text, word, trailingSpaceAt(text), tokens);
  }


  /** The point `offset` characters into row `rowEl`'s own text (a text node and an offset in it). */
  function pointAt(rowEl: HTMLElement, offset: number): [Node, number] | null {
    const cell = rowEl.querySelector<HTMLElement>(".text");
    if (!cell) return null;
    const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
    let left = offset;
    let last: Text | null = null;
    for (let n = walk.nextNode() as Text | null; n; n = walk.nextNode() as Text | null) {
      if (left <= n.length) return [n, left];
      left -= n.length;
      last = n;
    }
    return last ? [last, last.length] : [cell, 0];
  }

  // Colours that come (or go) redraw a line's pieces: a selection in the lines stays where it
  // was, by its rows and the offsets in their text.
  $effect.pre(() => {
    void colours;
    untrack(() => {
      const sel = window.getSelection();
      if (!sel || sel.rangeCount === 0 || !scroller || !sel.anchorNode || !sel.focusNode) return;
      const a = rowOf(sel.anchorNode);
      const f = rowOf(sel.focusNode);
      if (!a || !f || !scroller.contains(a) || !scroller.contains(f)) return;
      const kept = {
        anchor: [Number(a.dataset.row), textOffset(a, sel.anchorNode, sel.anchorOffset)],
        focus: [Number(f.dataset.row), textOffset(f, sel.focusNode, sel.focusOffset)],
      };
      void tick().then(() => {
        const at = (r: number) => scroller?.querySelector<HTMLElement>(`[data-row="${r}"]`) ?? null;
        const [ar, fr] = [at(kept.anchor[0]), at(kept.focus[0])];
        const p = ar && pointAt(ar, kept.anchor[1]);
        const q = fr && pointAt(fr, kept.focus[1]);
        if (p && q) window.getSelection()?.setBaseAndExtent(p[0], p[1], q[0], q[1]);
      });
    });
  });

  // --- Selection and copy --------------------------------------------------------------------


  function rowOf(node: Node | null): HTMLElement | null {
    const el = node instanceof Element ? node : (node?.parentElement ?? null);
    return el?.closest<HTMLElement>("[data-row]") ?? null;
  }

  /** The offset in row `rowEl`'s own text of a selection's end at `node`/`offset`. */
  function textOffset(rowEl: HTMLElement, node: Node, offset: number): number {
    const cell = rowEl.querySelector<HTMLElement>(".text");
    if (!cell) return 0;
    if (!cell.contains(node)) {
      return cell.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_PRECEDING ? 0 : (cell.textContent?.length ?? 0);
    }
    const range = document.createRange();
    range.setStart(cell, 0);
    range.setEnd(node, offset);
    return range.toString().length;
  }

  /** A copy anywhere in the window (⌘C, Edit › Copy): the view's own when it is of its lines. */
  function onCopy(e: ClipboardEvent) {
    if (e.defaultPrevented) return;
    if (allSelected && (section?.contains(document.activeElement) ?? false)) {
      e.preventDefault();
      e.clipboardData?.setData("text/plain", copiedText(rows, 0, 0, rows.length - 1, null));
      return;
    }
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return;
    const range = sel.getRangeAt(0);
    const a = rowOf(range.startContainer);
    const b = rowOf(range.endContainer);
    if (!a || !b || !scroller?.contains(a) || !scroller.contains(b)) return;
    e.preventDefault();
    const from = Number(a.dataset.row);
    const to = Number(b.dataset.row);
    const text = copiedText(rows, from, textOffset(a, range.startContainer, range.startOffset), to, textOffset(b, range.endContainer, range.endOffset));
    e.clipboardData?.setData("text/plain", text);
  }

  // The ends of a selection stay drawn while it lasts, so scrolling it out of view keeps it.
  $effect(() => {
    let frame = 0;
    const onChange = () => {
      frame ||= requestAnimationFrame(() => {
        frame = 0;
        const sel = window.getSelection();
        if (!sel || sel.rangeCount === 0 || sel.isCollapsed || !scroller) {
          if (pinned.length) pinned = [];
          return;
        }
        const ends = [rowOf(sel.anchorNode), rowOf(sel.focusNode)]
          .filter((el): el is HTMLElement => el !== null && scroller!.contains(el))
          .map((el) => Number(el.dataset.row));
        if (ends.join() !== pinned.join()) pinned = ends;
        if (ends.length) allSelected = false;
      });
    };
    document.addEventListener("selectionchange", onChange);
    return () => {
      document.removeEventListener("selectionchange", onChange);
      cancelAnimationFrame(frame);
    };
  });

  // --- Keys ----------------------------------------------------------------------------------

  /** Whether the focus is where a plain key is text (a field). */
  function typing(): boolean {
    const el = document.activeElement;
    return el instanceof HTMLElement && (el.isContentEditable || !!el.closest("input, textarea, select"));
  }

  /** Scrolls the next (1) or previous (-1) hunk to the top. */
  function goHunk(delta: 1 | -1) {
    if (!scroller || !isText) return;
    const at = hunkFrom(data.hunks, rowAt(scroller.scrollTop + 1), delta);
    if (at === null) return;
    scroller.scrollTop = layout.tops[at];
    onScroll();
  }

  /** Closes the view; the focus goes back to the list it came from (else the main view). */
  function close() {
    const from = origin;
    const inside = section?.contains(document.activeElement) ?? false;
    closeDiff(ds);
    // Once what it covered is back (no longer inert).
    void tick().then(() => {
      const list = listOf(from);
      if (list) list.focus({ preventScroll: true });
      else if (inside || document.activeElement === document.body) fallbackFocus?.();
    });
  }

  function step(delta: 1 | -1) {
    stepDiff(ds, delta);
  }

  /** Escape closes it, before anything under it takes the key: from inside it, its list, or nowhere. */
  function onKeyCapture(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.isComposing || e.defaultPrevented) return;
    if (overlays.dialog || overlays.menu) return;
    const focus = document.activeElement;
    const here = focus === null || focus === document.body || !!section?.contains(focus) || !!focus.closest("[data-diff-list]");
    if (!here) return;
    e.preventDefault();
    e.stopPropagation();
    close();
  }

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return;
    if (overlays.dialog || overlays.menu || typing()) return;
    if (e.key === "]" || e.key === "[") {
      e.preventDefault();
      step(e.key === "]" ? 1 : -1);
    } else if ((e.key === "n" || e.key === "p") && !e.shiftKey) {
      e.preventDefault();
      goHunk(e.key === "n" ? 1 : -1);
    }
  }

  function onBodyKey(e: KeyboardEvent) {
    const mod = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "a") {
      e.preventDefault();
      window.getSelection()?.removeAllRanges();
      allSelected = true;
    }
  }

  let section: HTMLElement | undefined = $state();

  const PREV_KEY = "[";
  const NEXT_KEY = "]";

  function lineWords(kind: "add" | "del" | "context" | "note", oldN: number | null, newN: number | null): string {
    if (kind === "add") return `Added line ${newN}`;
    if (kind === "del") return `Removed line ${oldN}`;
    return "";
  }

  const counts = $derived(diff && (body?.kind === "text" || body?.kind === "noText") ? { add: diff.additions, del: diff.deletions } : null);
  const status = $derived(file?.status ?? "M");
</script>

<svelte:window onkeydowncapture={onKeyCapture} onkeydown={onKey} />
<svelte:document oncopy={onCopy} />

<!-- A piece's text where the line is drawn piece by piece (it holds a NUL): as text nodes, a
     line or paragraph separator in a box of its own, as piecesHtml gives it. -->
{#snippet bare(text: string)}{#each separated(text) as part, n (n)}{#if isSeparator(part)}<span class="sep">{part}</span>{:else}{part}{/if}{/each}{/snippet}

{#if file}
  <section class="diff" class:wrap aria-label="Changes of {visibleText(file.path)}" data-testid="diff-view" data-path={file.path} bind:this={section}>
    <header class="head">
      <span class="status s-{status === '?' ? 'N' : status}" title={STATUS_NAMES[status]} aria-label={STATUS_NAMES[status]} data-testid="diff-status">{status}</span>
      <span class="path" title={file.oldPath ? `${file.oldPath} → ${file.path}` : file.path} data-testid="diff-path">
        {#if file.oldPath !== null && file.oldPath !== file.path}
          <MiddleText class="old" text={file.oldPath} keep={keepOf(file.oldPath)} title={null} dimThrough="/" /><span class="arrow" aria-label="renamed to">→</span>
        {/if}
        <MiddleText text={file.path} keep={keepOf(file.path)} title={null} dimThrough="/" />
      </span>
      {#if counts && (counts.add > 0 || counts.del > 0)}
        <span class="counts" data-testid="diff-counts" aria-label="{counts.add} added, {counts.del} removed"
          ><span class="add" class:zero={counts.add === 0}>+{groupDigits(counts.add)}</span> <span class="del" class:zero={counts.del === 0}>−{groupDigits(counts.del)}</span></span
        >
      {/if}
      {#if merge}
        <span class="against" data-testid="diff-against" title="A merge: compared with its first parent">against first parent</span>
      {/if}
      <span class="tools">
        <button class="icon-btn" aria-label="Previous file" title="Previous file ({PREV_KEY})" disabled={!prev} onclick={() => step(-1)} data-testid="diff-prev">
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M3.5 8.6 7 5.1l3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
        </button>
        <button class="icon-btn" aria-label="Next file" title="Next file ({NEXT_KEY})" disabled={!next} onclick={() => step(1)} data-testid="diff-next">
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M3.5 5.4 7 8.9l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
        </button>
        <span class="sep" aria-hidden="true"></span>
        <button class="icon-btn" aria-label="Copy path" title="Copy path" data-testid="diff-copy" onclick={(e) => void copyText(file.path, "path", e.currentTarget)}>
          <svg width="14" height="14" viewBox="0 0 12 12" aria-hidden="true"
            ><rect x="3.75" y="3.75" width="6.5" height="6.5" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.05" /><path
              d="M8.25 2.4v-.15c0-.55-.45-1-1-1H2.6c-.55 0-1 .45-1 1v4.65c0 .55.45 1 1 1h.15"
              fill="none"
              stroke="currentColor"
              stroke-width="1.05"
              stroke-linecap="round"
            /></svg
          >
        </button>
        <button
          class="icon-btn"
          aria-label="Open in editor"
          title={editorWhy ?? "Open in editor"}
          disabled={editorWhy !== null}
          data-testid="diff-editor"
          onclick={() => repoId !== null && void openInEditor(repoId, file.path)}
        >
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
            <path d="M8.2 2.6H3.4c-.5 0-.9.4-.9.9v7.1c0 .5.4.9.9.9h7.1c.5 0 .9-.4.9-.9V5.8" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" />
            <path d="M6.4 7.6 11.6 2.4M8.9 2.2h2.9v2.9" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button
          class="icon-btn"
          aria-label="Wrap long lines"
          aria-pressed={wrap}
          title={wrap ? "Long lines wrap: scroll them sideways instead" : "Wrap long lines"}
          data-testid="diff-wrap"
          onclick={() => void setDiffWrap(!wrap)}
        >
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
            <path d="M2.2 3.4h9.6M2.2 7h7.6a1.9 1.9 0 0 1 0 3.8H7.4M2.2 10.6h2.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
            <path d="M8.6 9.4 7.2 10.8l1.4 1.4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button class="icon-btn" aria-label="Close the changes" title="Close (Esc)" data-testid="diff-close" onclick={close}>
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M3.5 3.5l7 7M10.5 3.5l-7 7" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" /></svg>
        </button>
      </span>
    </header>

    {#if diff?.conflicted}
      <p class="banner warn" data-testid="diff-conflicted">
        This file has conflicts: these are its lines in the working tree, with git's markers. Resolve them in your editor.
      </p>
    {/if}
    {#if body?.kind === "text" && body.truncated}
      <p class="banner" data-testid="diff-truncated">Only the first {groupDigits(data.rows.length - data.hunks.length)} lines are shown: the rest is past what gg reads.</p>
    {/if}

    {#if ds.error !== null && diff && isText}
      <p class="banner warn" role="alert" data-testid="diff-reread-error">
        Could not read it again: {ds.error} These lines are as they were.
        <button class="link-btn" aria-busy={ds.loading} onclick={() => void loadDiff(ds, true)} data-testid="diff-reread-retry">Retry</button>
      </p>
    {/if}

    <!-- The monospace font's column, measured once. -->
    <span class="probe" aria-hidden="true" bind:this={probe}>{"0".repeat(64)}</span>

    {#if ds.error !== null && !diff}
      <div class="state" role="alert" data-testid="diff-error">
        <p><strong>Could not read the changes.</strong> {ds.error}</p>
        <button class="button" aria-busy={ds.loading} onclick={() => void loadDiff(ds)} data-testid="diff-retry">Retry</button>
      </div>
    {:else if !diff}
      <div class="state" aria-live="polite" data-testid="diff-loading">{#if slow}<p>Reading the changes…</p>{/if}</div>
    {:else if isText}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="body selectable"
        class:all={allSelected}
        role="region"
        aria-label="Lines of {visibleText(file.path)}"
        tabindex="0"
        bind:this={scroller}
        bind:clientHeight={viewH}
        bind:clientWidth={viewW}
        onscroll={onScroll}
        onkeydown={onBodyKey}
        onpointerdown={() => (allSelected = false)}
        data-testid="diff-body"
        style:--old-d={data.oldDigits}
        style:--new-d={data.newDigits}
      >
        <div class="inner" style:height="{layout.total}px" style:width={wrap ? undefined : `max(100%, calc(${gutterW}px + ${data.maxCols}ch + 28px))`}>
          {#each drawn as i (i)}
            {@const r = rows[i]}
            {#if r.kind === "hunk"}
              <div class="row hunk" data-row={i} data-hunk={r.at} style:top="{layout.tops[i]}px">
                <span class="gutter" aria-hidden="true"><span class="num">⋯</span><span class="num"></span><span class="mark"></span></span>
                <span class="hunk-text"
                  ><span class="range">@@ -{r.hunk.oldStart},{r.hunk.oldLines} +{r.hunk.newStart},{r.hunk.newLines} @@</span>{#if r.hunk.header}<span class="fn"
                      >{r.hunk.header}</span
                    >{/if}</span
                >
              </div>
            {:else}
              {@const l = r.line}
              {@const segs = segments(i)}
              <div class="row {l.kind}" class:cr={l.cr && data.crMixed} data-row={i} style:top="{layout.tops[i]}px">
                <span class="gutter"
                  ><span class="num" aria-hidden="true">{l.old ?? ""}</span><span class="num" aria-hidden="true">{l.new ?? ""}</span><span class="mark" aria-hidden="true"
                    >{l.kind === "add" ? "+" : l.kind === "del" ? "−" : l.kind === "note" ? "\\" : ""}</span
                  >{#if l.kind === "add" || l.kind === "del"}<span class="sr">{lineWords(l.kind, l.old, l.new)}:</span>{/if}</span
                ><span class="text"
                  >{#if drawnAsHtml(segs)}{@html piecesHtml(segs)}{:else}{#each segs as s, k (k)}{#if s.mark || s.syn}<span class={pieceClass(s)}>{@render bare(s.text)}</span
                      >{:else}{@render bare(s.text)}{/if}{/each}{/if}</span
                >
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {:else}
      <div class="state" data-testid="diff-state" data-kind={body?.kind}>
        {#if body?.kind === "binary"}
          <p>A binary file: its changes cannot be shown as lines.</p>
        {:else if body?.kind === "tooLarge"}
          <p>
            Too large to show at once{body.size !== null ? ` (${sizeWords(body.size)})` : ""}: reading every line could slow gg down.
          </p>
          {#if body.canShow}
            <button class="button" onclick={() => showAnyway(ds)} data-testid="diff-anyway">Show anyway</button>
          {/if}
        {:else if body?.kind === "noText" && diff}
          <p>{noTextWords(diff)}</p>
        {:else if body?.kind === "submodule"}
          <p>{submoduleWords(body.old, body.new)}</p>
        {:else if body?.kind === "notGiven"}
          <p>
            {diff?.status === "R" ? "Renamed, with changed lines" : diff?.status === "C" ? "Copied, with changed lines" : "Changed lines"} GitHub does not include (it
            leaves out those of large or binary files): open the pull request in the browser to see them.
          </p>
        {:else if body?.kind === "unchanged" || body?.kind === "missing" || (body?.kind === "text" && rows.length === 0)}
          <p data-testid="diff-gone">
            {body?.kind === "missing" ? "This file is not there any more." : "No changes now: it was committed, or put back as it was."}
          </p>
          <button class="button" onclick={close} data-testid="diff-gone-close">Close</button>
        {/if}
        {#if ds.error !== null}
          <p class="note">Could not read it again: {ds.error}</p>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .diff {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg);
  }

  /* As the details panel's files header: one line, the tools at its end. */
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    height: 36px;
    padding: 0 6px 0 12px;
    border-bottom: 1px solid var(--border);
    font-size: var(--fs-sm);
    min-width: 0;
  }

  .status {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    background: color-mix(in srgb, currentColor 13%, transparent);
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 700;
  }

  /* The app's file colours: A green, M amber, D red, R blue. */
  .s-A {
    color: var(--badge-success);
  }

  .s-M,
  .s-T {
    color: var(--badge-warning);
  }

  .s-D,
  .s-U {
    color: var(--badge-danger);
  }

  .s-R,
  .s-C {
    color: var(--badge-info);
  }

  .s-N {
    color: var(--text-muted);
  }

  .path {
    display: flex;
    align-items: center;
    gap: 5px;
    flex: 0 1 auto;
    min-width: 0;
    font-weight: 600;
    white-space: nowrap;
  }

  .path :global(.mid) {
    flex: 0 1 auto;
  }

  .path :global(.old) {
    font-weight: 500;
    color: var(--text-muted);
  }

  .arrow {
    flex: none;
    color: var(--text-faint);
  }

  .counts {
    flex: none;
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
    white-space: nowrap;
  }

  .counts .add {
    color: var(--success);
  }

  .counts .del {
    color: var(--danger);
  }

  .counts .zero {
    color: var(--text-faint);
  }

  .against {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: var(--fs-xs);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .tools {
    display: flex;
    align-items: center;
    gap: 1px;
    flex: none;
    margin-left: auto;
  }

  .tools .icon-btn {
    width: 26px;
    height: 26px;
  }

  .icon-btn[aria-pressed="true"] {
    background: var(--bg-selected);
    color: var(--accent);
  }

  /* The toolbar's divider only: a line's separator character has the same class (`.text .sep`). */
  .tools .sep {
    width: 1px;
    height: 16px;
    margin: 0 4px;
    background: var(--border);
  }

  .banner {
    flex: none;
    margin: 0;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-chrome);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    line-height: 1.45;
  }

  .banner.warn {
    background: color-mix(in srgb, var(--warning) 9%, var(--bg));
    color: var(--text);
  }

  /* As the other panels' text buttons. */
  .link-btn {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font-size: inherit;
    font-weight: 550;
    cursor: pointer;
  }

  .link-btn:hover {
    text-decoration: underline;
  }

  .link-btn:focus-visible {
    border-radius: 3px;
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .probe {
    position: absolute;
    visibility: hidden;
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: pre;
    pointer-events: none;
  }

  /* --- The lines --- */

  .body {
    position: relative;
    flex: 1 1 0;
    min-height: 0;
    overflow: auto;
    outline: none;
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 20px;
    tab-size: 4;
    -moz-tab-size: 4;
    overscroll-behavior: contain;
  }

  .body:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus-ring);
  }

  .inner {
    position: relative;
    min-width: 100%;
    contain: layout;
  }

  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    min-height: 20px;
    /* What the row's tint lays over: the gutters take it too, so text scrolled under them is hidden. */
    --tint: transparent;
    background: var(--tint);
  }

  .row.add {
    --tint: var(--diff-add-bg);
  }

  .row.del {
    --tint: var(--diff-del-bg);
  }

  .row.hunk {
    --tint: var(--diff-hunk-bg);
    color: var(--text-muted);
  }

  /* The numbers and the marker stay put while the text scrolls sideways. */
  .gutter {
    position: sticky;
    left: 0;
    z-index: 1;
    display: flex;
    flex: none;
    background: linear-gradient(var(--tint), var(--tint)), var(--bg);
    user-select: none;
    -webkit-user-select: none;
  }

  .num {
    flex: none;
    padding: 0 8px;
    color: var(--text-faint);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .num:first-child {
    width: calc(var(--old-d) * 1ch + 16px);
  }

  .num:nth-child(2) {
    width: calc(var(--new-d) * 1ch + 16px);
    border-right: 1px solid var(--border);
  }

  .mark {
    flex: none;
    width: 18px;
    text-align: center;
  }

  .add .mark {
    color: var(--diff-add-mark);
    font-weight: 700;
  }

  .del .mark {
    color: var(--diff-del-mark);
    font-weight: 700;
  }

  .note .mark,
  .note .text {
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-style: italic;
  }

  .text {
    flex: 1 0 auto;
    padding: 0 12px 0 4px;
    white-space: pre;
    color: var(--text);
  }

  .wrap .text {
    flex: 1 1 0;
    min-width: 0;
    white-space: break-spaces;
    overflow-wrap: anywhere;
    word-break: break-all;
  }

  /* A line or paragraph separator in the text (see piecesHtml): WebKit breaks the line at one,
     and inside this box the break changes nothing of the row. */
  .text :global(.sep) {
    display: inline-block;
  }

  /* The part of the line that changed, against the line that replaced it. */
  .text :global(.word) {
    border-radius: 2px;
  }

  /* A changed part the syntax colours cut into pieces: one shape, rounded at its ends only. */
  .text :global(.word.cut-start) {
    border-radius: 2px 0 0 2px;
  }

  .text :global(.word.cut-middle) {
    border-radius: 0;
  }

  .text :global(.word.cut-end) {
    border-radius: 0 2px 2px 0;
  }

  .add .text :global(.word) {
    background: var(--diff-add-word);
  }

  .del .text :global(.word) {
    background: var(--diff-del-word);
  }

  /* Syntax colours: a colour only, never a weight or a style (a row's size stays as it is
     when they come). Fifteen classes in seven inks. */
  .text :global(.syn-comment) {
    color: var(--syn-comment);
  }

  /* On the changed part's stronger tint, a comment takes a stronger grey to stay legible. */
  .text :global(.word.syn-comment) {
    color: var(--syn-comment-changed);
  }

  .text :global(.syn-keyword),
  .text :global(.syn-tag) {
    color: var(--syn-keyword);
  }

  .text :global(.syn-string),
  .text :global(.syn-regex),
  .text :global(.syn-markup) {
    color: var(--syn-string);
  }

  .text :global(.syn-number),
  .text :global(.syn-constant),
  .text :global(.syn-escape) {
    color: var(--syn-number);
  }

  .text :global(.syn-type),
  .text :global(.syn-attr) {
    color: var(--syn-type);
  }

  .text :global(.syn-function),
  .text :global(.syn-property),
  .text :global(.syn-heading) {
    color: var(--syn-function);
  }

  .text :global(.syn-punct) {
    color: var(--syn-punct);
  }

  /* Trailing whitespace on a changed line: there, and seen. */
  .text :global(.ws) {
    background: repeating-linear-gradient(135deg, transparent 0 3px, color-mix(in srgb, currentColor 22%, transparent) 3px 4px);
  }

  .add .text :global(.ws) {
    background-color: var(--diff-add-word);
  }

  .del .text :global(.ws) {
    background-color: var(--diff-del-word);
  }

  /* A CR where changed lines mix CR LF and LF. */
  .row.cr .text::after {
    content: "␍";
    margin-left: 2px;
    color: var(--text-faint);
  }

  .hunk-text {
    flex: 1 0 auto;
    padding: 0 12px 0 4px;
    white-space: nowrap;
  }

  .hunk-text .range {
    color: var(--text-muted);
  }

  .hunk-text .fn {
    margin-left: 10px;
    color: var(--text-muted);
    font-family: var(--font-mono);
  }

  .hunk .num:first-child {
    color: var(--text-faint);
    text-align: center;
  }

  .body.all .text {
    background: color-mix(in srgb, var(--accent) 24%, transparent);
  }

  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* --- States --- */

  .state {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 16px 16px;
    color: var(--text-muted);
    font-size: var(--fs-sm);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .state strong {
    color: var(--text);
    font-weight: 600;
  }

  .state .note {
    color: var(--text-faint);
    font-size: var(--fs-xs);
  }

  .button {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg-elevated);
    color: var(--text);
    font-size: var(--fs-sm);
    font-weight: 550;
  }

  .button:hover {
    background: var(--bg-hover);
  }

  .button:active {
    background: var(--bg-pressed);
  }

  .button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
