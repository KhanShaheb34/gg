<!--
  The files a pull request changes, in its view (on the Pull requests page and in the side
  panel's Pull request tab, read for the repository its page is on): a header that opens
  and closes it as Checks does (the count, and "+N −M" in all), then the files as "Committed on
  branch" lists them (FileChangeList: name, folder, old path of a rename, lines, status letter);
  a file's row shows its changes from the lines GitHub gave with the list (no other read), where
  the graph is in the side panel, over the page on the Pull requests page (DiffView); GitHub
  leaves out those of large or binary files, and the view says so. Read with the rest of the pull request (when its page shows, and on
  Refresh), never on the checks' polls. Open while there are a few; closed when there are very
  many (more than 50), and the first 500 drawn, then "and N more". Its states, in one quiet
  line: reading, none, could not be read (with Retry), more than GitHub lists (3,000).
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { groupDigits } from "../format";
  import { filesOf, loadFiles, type PrRef } from "../state/inbox.svelte";
  import { currentIn, diffOf, followList, openDiff, type DiffFile, type DiffOrigin } from "../state/diff.svelte";
  import type { FileChange, PrFile } from "../types";
  import FileChangeList from "./FileChangeList.svelte";

  /**
   * `refresh`: read again when it changes (the user refreshed, the list reloaded). `diffHost`:
   * where a file's changes show (a repository tab's view, null: the Pull requests page's).
   */
  type Props = { pr: PrRef; refresh?: unknown; diffHost?: number | null };
  let { pr, refresh, diffHost = null }: Props = $props();

  const diff = $derived(diffOf(diffHost));
  const origin: DiffOrigin = $derived({ kind: "pr", key: pr.key });
  const current = $derived(currentIn(diff, origin));
  const asFile = (f: PrFile): DiffFile => ({
    path: f.path,
    oldPath: f.oldPath,
    status: f.status,
    patch: f.patch ?? null,
    linesChanged: (f.additions ?? 0) + (f.deletions ?? 0) > 0,
  });
  function showChanges(file: FileChange, all: FileChange[]) {
    openDiff(diff, origin, (all as PrFile[]).map(asFile), asFile(file as PrFile));
  }

  /** Most files drawn at once. */
  const DRAWN = 500;
  /** More than this: closed until opened. */
  const MANY = 50;

  const key = $derived(pr.key);
  const known = $derived(filesOf(pr));
  const data = $derived(known?.data ?? null);
  let chosen = $state<boolean | null>(null);
  const open = $derived(chosen ?? (data !== null && data.files.length <= MANY));
  const totals = $derived(
    data
      ? data.files.reduce((t, f) => ({ add: t.add + (f.additions ?? 0), del: t.del + (f.deletions ?? 0) }), { add: 0, del: 0 })
      : null,
  );

  // Read again (Refresh, the list reloaded): a diff shown from this list follows it, never
  // showing lines the list no longer has.
  $effect(() => {
    const files = data?.files;
    if (!files) return;
    untrack(() => followList(diff, origin, (files as PrFile[]).map(asFile)));
  });

  // When its page shows (another pull request: its own), and on Refresh.
  $effect(() => {
    void key;
    void refresh;
    untrack(() => {
      chosen = null;
      void loadFiles(pr);
    });
  });
</script>

<section class="files" aria-label="Files changed" data-testid="pr-files" data-state={data ? (data.files.length === 0 ? "none" : "listed") : known?.error ? "failed" : "loading"}>
  <button
    class="section-head"
    type="button"
    aria-expanded={data && data.files.length > 0 ? open : undefined}
    disabled={!data || data.files.length === 0}
    data-testid="pr-files-toggle"
    onclick={() => (chosen = !open)}
  >
    <svg class="chevron" class:open class:none={!data || data.files.length === 0} width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      <path d="M3.5 2l3 3-3 3" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
    <span class="title">Files changed</span>
    {#if data}
      <span class="count" data-testid="pr-files-count">{groupDigits(data.files.length)}{data.truncated ? "+" : ""}</span>
      {#if totals && data.files.length > 0}
        <span class="summary" aria-label="{totals.add} lines added, {totals.del} removed"><span class="add">+{groupDigits(totals.add)}</span> <span class="del">−{groupDigits(totals.del)}</span></span>
      {/if}
    {/if}
  </button>
  {#if known?.error}
    <p class="line failed" role="status" data-testid="pr-files-failed">
      <span class="why">Could not read the files: {known.error}</span>
      <button class="retry" type="button" disabled={known.loading} onclick={() => void loadFiles(pr)}>{known.loading ? "Retrying…" : "Retry"}</button>
    </p>
  {:else if !data}
    <p class="line" role="status" data-testid="pr-files-loading">Reading the files…</p>
  {:else if data.files.length === 0}
    <p class="line" data-testid="pr-files-none">No files changed.</p>
  {/if}
  {#if data && data.truncated}
    <p class="line" data-testid="pr-files-truncated">GitHub lists the first {groupDigits(data.files.length)} files of this pull request: open it in the browser for the rest.</p>
  {/if}
  {#if data && open && data.files.length > 0}
    <FileChangeList
      label="Files changed in #{pr.number}"
      files={data.files.slice(0, DRAWN)}
      more={data.files.length - Math.min(DRAWN, data.files.length)}
      testid="pr-file"
      listTestid="pr-files-list"
      moreTestid="pr-files-more"
      onopen={showChanges}
      {current}
      diffList="pr"
    />
  {/if}
</section>

<style>
  .files {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  /* As Checks' header: a quiet label and what it holds, the whole row the toggle. */
  .section-head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-width: 0;
    height: 30px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    text-align: left;
  }

  .section-head:not(:disabled):hover {
    background: var(--bg-hover);
  }

  .section-head:focus-visible {
    outline-offset: -2px;
  }

  .chevron {
    flex: none;
    color: var(--text-faint);
    transition: transform 80ms var(--ease);
  }

  .chevron.open {
    transform: rotate(90deg);
  }

  .chevron.none {
    visibility: hidden;
  }

  .title {
    flex: none;
    color: var(--text);
    font-size: var(--fs-sm);
    font-weight: 600;
  }

  .count {
    flex: none;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--bg-chrome);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    line-height: 16px;
  }

  .summary {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .add {
    color: var(--success);
  }

  .del {
    color: var(--danger);
  }

  .line {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0;
    padding: 0 12px 6px 28px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
    line-height: 1.45;
  }

  .why {
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .retry {
    flex: none;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: var(--fs-xs);
    font-weight: 550;
  }

  .retry:disabled {
    color: var(--text-faint);
  }

  /* The rows as "Committed on branch" draws them, indented under the header like Checks'. */
  .files :global(.file-list) {
    margin-bottom: 6px;
  }
</style>
