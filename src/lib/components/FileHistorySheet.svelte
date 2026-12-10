<!--
  History and blame of one file, in a sheet over the window, opened from the file's menu.

  History: the commits that changed it, newest first, through its renames (the name it had
  before said on the commit that renamed it). A click on one (or Enter) closes the sheet, goes
  to the commit in the graph and shows the file's changes in it.

  Blame: the file's lines, each run of lines from one commit under that commit's short hash,
  author and date (said once, on the run's first line); lines not committed yet say so. A
  click on a commit goes to it in the graph. Only the lines in view are drawn.

  Both are read when first shown, and say what they are while reading (once it takes a
  moment), when there is nothing, and when they could not be read (Retry).
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { formatDate, formatDateLong, groupDigits, shortHash, visibleText } from "../format";
  import { api } from "../ipc";
  import { app, toast } from "../state/app.svelte";
  import { diffOf, openDiff, type DiffFile } from "../state/diff.svelte";
  import { findRepoView } from "../state/repo.svelte";
  import type { BlameCommit, FileAt, FileBlame, FileCommit, FileHistory } from "../types";
  import Segmented from "./Segmented.svelte";
  import Sheet from "./Sheet.svelte";

  type Tab = "history" | "blame";
  type Props = {
    repoId: number;
    /** Relative to the top of the worktree. */
    path: string;
    /** Where it is looked at: a worktree's file, or a commit's. */
    at: FileAt;
    /** The name HEAD has it under, where that is another (a rename staged, not committed yet): its History is read by that. */
    headPath?: string;
    tab?: Tab;
    close: () => void;
  };

  let { repoId, path, at, headPath, tab: firstTab = "history", close }: Props = $props();

  // svelte-ignore state_referenced_locally
  let tab = $state<Tab>(firstTab);
  const name = $derived(path.slice(path.lastIndexOf("/") + 1));

  type Read<T> = { data: T | null; error: string | null; loading: boolean; slow: boolean };
  const fresh = <T,>(): Read<T> => ({ data: null, error: null, loading: false, slow: false });
  let history = $state<Read<FileHistory>>(fresh());
  let blame = $state<Read<FileBlame>>(fresh());

  /** Reads into `into` with `ask`; "Reading" is said only once it has taken a moment. */
  async function read<T>(into: Read<T>, ask: () => Promise<T>) {
    if (into.loading) return;
    into.loading = true;
    into.error = null;
    const timer = setTimeout(() => (into.slow = true), 250);
    try {
      into.data = await ask();
    } catch (e) {
      into.error = e instanceof Error ? e.message : String(e);
    } finally {
      clearTimeout(timer);
      into.loading = false;
      into.slow = false;
    }
  }
  const readHistory = () => read(history, () => api.fileHistory(repoId, `history-${repoId}`, at, headPath ?? path));
  const readBlame = () => read(blame, () => api.fileBlame(repoId, `blame-${repoId}`, at, path));

  // Each is read when first shown.
  $effect(() => {
    const which = tab;
    untrack(() => {
      if (which === "history" && history.data === null && history.error === null) void readHistory();
      if (which === "blame" && blame.data === null && blame.error === null) void readBlame();
    });
  });

  /** The latest click's turn: an earlier one still on its way does nothing once it lands. */
  let going = 0;
  /** The sheet was closed (by the user, or by a click that went): nothing still on its way acts. */
  let closed = false;
  function dismiss() {
    closed = true;
    close();
  }

  /**
   * Goes to commit `hash` in the graph; with `file`, shows its changes there. The sheet closes
   * once the graph has the commit selected; it stays open (to try again) when the commit is
   * not shown in the graph as filtered, or could not be looked up or selected.
   */
  async function goTo(hash: string, file?: FileCommit) {
    const view = findRepoView(repoId);
    if (!view) return;
    const turn = ++going;
    const current = () => turn === going && !closed;
    let index: number | null;
    try {
      index = await api.findRow(repoId, hash);
    } catch (e) {
      if (current()) toast("error", `That commit could not be looked for in the graph: ${e instanceof Error ? e.message : String(e)}`);
      return;
    }
    if (!current()) return;
    if (index === null) {
      toast("info", "That commit is not shown in the graph as filtered.");
      return;
    }
    const selected = await view.selectRow(index, true, { hash });
    if (!current()) return;
    if (!selected) {
      toast("error", "The graph could not show that commit. Try again.");
      return;
    }
    dismiss();
    if (file) {
      const shown: DiffFile = { path: file.path, oldPath: file.oldPath, status: file.status };
      openDiff(diffOf(repoId), { kind: "commit", commit: hash, parents: file.parents }, [shown], shown);
    }
  }

  // ---- History's keys ----

  let active = $state(0);
  let list: HTMLUListElement | undefined = $state();
  function onListKey(e: KeyboardEvent) {
    const commits = history.data?.commits ?? [];
    if (commits.length === 0) return;
    let next = active;
    if (e.key === "ArrowDown") next = Math.min(commits.length - 1, active + 1);
    else if (e.key === "ArrowUp") next = Math.max(0, active - 1);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = commits.length - 1;
    else if (e.key === "Enter") {
      e.preventDefault();
      void goTo(commits[active].hash, commits[active]);
      return;
    } else return;
    e.preventDefault();
    active = next;
    list?.children[next]?.scrollIntoView({ block: "nearest" });
  }

  // ---- Blame's rows ----

  /** Height of one line, px. */
  const LINE_H = 20;
  const OVERSCAN = 20;
  let scroller: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let viewH = $state(480);

  const body = $derived(blame.data?.body ?? null);
  const lines = $derived(body?.kind === "lines" ? body : null);
  /** The first line in view. */
  const top = $derived(Math.max(0, Math.floor(scrollTop / LINE_H)));
  const first = $derived(Math.max(0, top - OVERSCAN));
  const last = $derived(lines ? Math.min(lines.lines.length, Math.ceil((scrollTop + viewH) / LINE_H) + OVERSCAN) : 0);
  const drawn = $derived.by(() => {
    if (!lines) return [];
    const rows: { n: number; text: string; commit: BlameCommit; starts: boolean; says: boolean; alt: boolean }[] = [];
    for (let i = first; i < last; i++) {
      const owner = lines.owners[i];
      rows.push({
        n: i + 1,
        text: lines.lines[i],
        commit: lines.commits[owner],
        starts: i === 0 || lines.owners[i - 1] !== owner,
        // A run's commit is said on its first line, and on the first line in view (a long
        // run scrolled past its start still says whose it is).
        says: i === 0 || lines.owners[i - 1] !== owner || i === top,
        alt: bands[i] === 1,
      });
    }
    return rows;
  });
  /** Each line's band (0 or 1): runs of lines from one commit alternate, so a run reads as one block. */
  const bands = $derived.by(() => {
    if (!lines) return new Uint8Array(0);
    const out = new Uint8Array(lines.owners.length);
    let band = 0;
    for (let i = 1; i < out.length; i++) {
      if (lines.owners[i] !== lines.owners[i - 1]) band ^= 1;
      out[i] = band;
    }
    return out;
  });
  /**
   * The blame scrolled: a commit's button that has the focus and stops being drawn (a run's
   * commit is said on its first line in view only) gives the focus to the region first, so it
   * stays in the sheet.
   */
  function onBlameScroll(e: Event) {
    const el = e.currentTarget as HTMLDivElement;
    const next = el.scrollTop;
    const now = document.activeElement;
    if (lines && now instanceof HTMLElement && now !== el && el.contains(now)) {
      const i = Number(now.closest<HTMLElement>("[data-line]")?.dataset.line ?? 1) - 1;
      const says = i === 0 || lines.owners[i - 1] !== lines.owners[i] || i === Math.max(0, Math.floor(next / LINE_H));
      if (!says) el.focus({ preventScroll: true });
    }
    scrollTop = next;
  }

  /** Columns the line numbers need. */
  const digits = $derived(String(lines?.lines.length ?? 1).length);

  $effect(() => {
    if (!scroller) return;
    const el = scroller;
    // Shown again after History was: where it was scrolled to, which the rows drawn go by.
    el.scrollTop = untrack(() => scrollTop);
    const observer = new ResizeObserver(() => (viewH = el.clientHeight));
    observer.observe(el);
    return () => observer.disconnect();
  });

  // What was read takes the keys once it shows, unless they are somewhere of their own by
  // then (the tabs, Close): the sheet itself had them while there was nothing to show.
  $effect(() => {
    const el = tab === "history" ? list : scroller;
    if (!el) return;
    const now = document.activeElement;
    if (now === null || now === document.body || now.getAttribute("role") === "dialog") el.focus({ preventScroll: true });
  });

  const when = (secs: number) => formatDate(secs, app.settings.dateFormat);
  const whenLong = (secs: number) => formatDateLong(secs, app.settings.dateFormat);
</script>

<Sheet title={visibleText(name)} width={920} onClose={dismiss} testid="file-history">
  {#snippet aside()}
    <Segmented
      label="What to show of the file"
      options={[
        { value: "history", label: "History", title: "The commits that changed it" },
        { value: "blame", label: "Blame", title: "Who last changed each line" },
      ]}
      value={tab}
      onchange={(v) => (tab = v)}
      testid="file-history-tabs"
    />
  {/snippet}
  <div class="body">
    <p class="path" title={path} data-testid="file-history-path"><bdi>{visibleText(path)}</bdi></p>
    {#if tab === "history"}
      {#if history.error !== null}
        <div class="state" role="alert" data-testid="file-history-error">
          <p>The history could not be read: {history.error}</p>
          <button class="button" onclick={() => void readHistory()}>Retry</button>
        </div>
      {:else if history.data === null}
        <div class="state" aria-live="polite">{#if history.slow}<p>Reading the history…</p>{/if}</div>
      {:else if history.data.commits.length === 0}
        <div class="state" data-testid="file-history-none"><p>No commit has changed this file yet.</p></div>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
        <ul
          class="commits"
          role="listbox"
          aria-label="Commits that changed {visibleText(name)}"
          tabindex="0"
          data-autofocus
          aria-activedescendant="fh-{active}"
          bind:this={list}
          onkeydown={onListKey}
          data-testid="file-history-list"
        >
          {#each history.data.commits as c, i (c.hash)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="fh-{i}"
              class="commit"
              class:active={i === active}
              role="option"
              aria-selected={i === active}
              onclick={() => {
                active = i;
                void goTo(c.hash, c);
              }}
              data-testid="file-history-commit"
            >
              <span class="status s-{c.status}" aria-hidden="true">{c.status}</span>
              <span class="what">
                <bdi class="subject">{visibleText(c.subject)}</bdi>
                {#if c.oldPath !== null}
                  <span class="renamed" title={c.oldPath}>{c.status === "C" ? "copied" : "renamed"} from <bdi>{visibleText(c.oldPath)}</bdi></span>
                {/if}
              </span>
              <span class="author">{visibleText(c.author)}</span>
              <span class="date" title={whenLong(c.time)}>{when(c.time)}</span>
              <span class="hash">{shortHash(c.hash)}</span>
            </li>
          {/each}
          {#if history.data.truncated}
            <li class="more" role="presentation" data-testid="file-history-more">
              Only the newest {groupDigits(history.data.commits.length)} commits are listed.
            </li>
          {/if}
        </ul>
      {/if}
    {:else if blame.error !== null}
      <div class="state" role="alert" data-testid="file-blame-error">
        <p>The blame could not be read: {blame.error}</p>
        <button class="button" onclick={() => void readBlame()}>Retry</button>
      </div>
    {:else if body === null}
      <div class="state" aria-live="polite">{#if blame.slow}<p>Reading who changed each line…</p>{/if}</div>
    {:else if body.kind !== "lines"}
      <div class="state" data-testid="file-blame-state" data-kind={body.kind}>
        <p>
          {#if body.kind === "binary"}
            A binary file has no lines to blame.
          {:else if body.kind === "tooLarge"}
            This file is too large to blame here.
          {:else if body.kind === "deleted"}
            This file is deleted on the disk: there are no lines to blame.
          {:else if at.kind === "worktree"}
            This file is not committed yet: there is nothing to blame.
          {:else}
            This file is not in that commit.
          {/if}
        </p>
      </div>
    {:else if body.lines.length === 0}
      <div class="state" data-testid="file-blame-state" data-kind="empty"><p>The file is empty.</p></div>
    {:else}
      <!-- A region that scrolls takes the keys, so the arrows and Page Down scroll it. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="blame"
        role="region"
        aria-label="Blame of {visibleText(name)}"
        tabindex="0"
        data-autofocus
        bind:this={scroller}
        onscroll={onBlameScroll}
        style:--digits={digits}
        data-testid="file-blame"
      >
        <div class="lines" style:height="{body.lines.length * LINE_H}px">
          <div class="window" style:transform="translateY({first * LINE_H}px)">
            {#each drawn as row (row.n)}
              <div class="line" class:alt={row.alt} class:starts={row.starts} data-line={row.n}>
                {#if !row.says}
                  <span class="who"></span>
                {:else if row.commit.uncommitted}
                  <span class="who uncommitted">Not committed yet</span>
                {:else}
                  <button
                    class="who"
                    title="{row.commit.subject}\n{row.commit.author}, {whenLong(row.commit.time)}"
                    onclick={() => void goTo(row.commit.hash)}
                    data-testid="file-blame-commit"
                  >
                    <span class="hash">{shortHash(row.commit.hash)}</span>
                    <span class="by">{visibleText(row.commit.author)}</span>
                    <span class="on">{when(row.commit.time)}</span>
                  </button>
                {/if}
                <span class="n" aria-hidden="true">{row.n}</span>
                <span class="text">{row.text}</span>
              </div>
            {/each}
          </div>
        </div>
      </div>
    {/if}
  </div>
</Sheet>

<style>
  .body {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-width: 0;
    /* A steady height: History and Blame change places without the sheet resizing. */
    height: min(640px, calc(100vh - var(--titlebar-h) - 90px));
  }

  .path {
    flex: none;
    padding: 8px 18px;
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    flex: 1 1 auto;
    padding: 24px;
    color: var(--text-muted);
    text-align: center;
  }

  .commits {
    flex: 1 1 auto;
    min-height: 0;
    margin: 0;
    padding: 6px 8px;
    list-style: none;
    overflow-y: auto;
    outline: none;
  }

  .commit {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) minmax(0, 150px) 132px 72px;
    align-items: center;
    gap: 10px;
    min-height: 30px;
    padding: 3px 10px;
    border-radius: 6px;
    cursor: default;
  }

  .commit:hover {
    background: var(--bg-hover);
  }

  .commits:focus-visible .commit.active {
    background: var(--bg-selected);
  }

  .status {
    display: inline-grid;
    place-items: center;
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

  .s-D {
    color: var(--badge-danger);
  }

  .s-R,
  .s-C {
    color: var(--badge-info);
  }

  .what {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }

  .subject {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .renamed {
    flex: 0 1 auto;
    min-width: 60px;
    color: var(--text-faint);
    font-size: var(--fs-sm);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .author,
  .date {
    color: var(--text-muted);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .date {
    font-variant-numeric: tabular-nums;
  }

  .hash {
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }

  .commit .hash {
    text-align: right;
  }

  .more {
    padding: 10px;
    color: var(--text-faint);
    font-size: var(--fs-sm);
    text-align: center;
  }

  .blame {
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
    outline: none;
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }

  /* Where the arrows and Page Down scroll, from the keyboard. */
  .blame:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  .lines {
    position: relative;
    min-width: max-content;
  }

  .window {
    min-width: 100%;
    width: max-content;
  }

  .line {
    display: flex;
    align-items: center;
    height: 20px;
    white-space: pre;
  }

  .line.alt {
    background: color-mix(in srgb, var(--text) 3%, transparent);
  }

  .who {
    position: sticky;
    left: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    width: 290px;
    height: 100%;
    padding: 0 10px 0 18px;
    border: 0;
    border-right: 1px solid var(--border);
    background: var(--bg-elevated);
    color: var(--text-muted);
    font: inherit;
    font-family: var(--font-ui);
    font-size: var(--fs-sm);
    text-align: left;
    overflow: hidden;
  }

  .line.alt .who {
    background: color-mix(in srgb, var(--text) 3%, var(--bg-elevated));
  }

  button.who {
    cursor: pointer;
  }

  button.who:hover .hash,
  button.who:focus-visible .hash {
    color: var(--accent);
    text-decoration: underline;
  }

  button.who:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  .who.uncommitted {
    color: var(--text-faint);
    font-style: italic;
  }

  .who .hash {
    flex: none;
  }

  .by {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .on {
    flex: none;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
  }

  .n {
    flex: none;
    width: calc(var(--digits) * 1ch + 20px);
    padding-right: 10px;
    color: var(--text-faint);
    text-align: right;
    user-select: none;
  }

  .text {
    padding-right: 18px;
    tab-size: 4;
  }
</style>
