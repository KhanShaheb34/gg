<!--
  A read-only list of the files a change touches, as the Commit tab's "Committed on branch"
  shows them (and a pull request's page, its Files): each file's name, its folder muted (its
  old path after a rename), the lines added and removed (none when there is no count, as for a
  binary file: "binary", as the commit details say it) and its status letter in the app's file
  colours. With `onopen`, a row shows the file's changes where the graph is (a click, or Enter
  on the row the keys are on; arrows move, and while the changes show they follow), the row
  whose changes show marked as the current one; its text can still be selected, and its menu
  (a right-click) shows its changes, its history and blame (with `historyAt`), copies its path, or opens it in the editor or the file
  manager when it is in the active worktree of `repoId`. `more`: how many more there are than
  listed ("and N more").
-->
<script lang="ts">
  import { groupDigits, visibleText } from "../format";
  import { openFileMenu } from "../state/fileMenu";
  import type { FileAt, FileChange } from "../types";

  type Props = {
    id?: string;
    /** What the list is, for a screen reader. */
    label: string;
    files: FileChange[];
    more?: number;
    testid: string;
    listTestid: string;
    moreTestid: string;
    /** The open repository the files are in (its active worktree), for Open in editor and Reveal; null: Copy path only. */
    repoId?: number | null;
    /** Why none of them can be opened from here (another worktree's), if so. */
    notHere?: string;
    /** Shows a file's changes (and the files, for previous and next). */
    onopen?: (file: FileChange, files: FileChange[]) => void;
    /** The pointer rests on a file's row (its changes are worked out ahead). */
    onhover?: (file: FileChange) => void;
    /** The file whose changes show, if they were opened from here. */
    current?: string | null;
    /** The list the diff view hands the focus back to (DiffOrigin's kind). */
    diffList?: string;
    /** Where the files are looked at for History and blame (a commit of the open repository); without it, no such item. */
    historyAt?: FileAt | null;
  };

  let { id, label, files, more = 0, testid, listTestid, moreTestid, repoId = null, notHere, onopen, onhover, current = null, diffList, historyAt = null }: Props = $props();

  const uid = Math.random().toString(36).slice(2, 8);
  /** The row the keys are on (-1: none yet). */
  let active = $state(-1);
  // While this list's file is shown, the keys are on it, however it came to be shown (the
  // view's previous and next, a menu, the list read again); otherwise they move on their own.
  $effect(() => {
    const at = current === null ? -1 : files.findIndex((f) => f.path === current);
    if (at >= 0) active = at;
  });
  let list: HTMLUListElement | undefined = $state();

  function menuAt(row: HTMLElement, at: { x: number; y: number }, keyboard: boolean) {
    const path = row.dataset.path;
    if (!path) return;
    const deleted = row.dataset.status === "D" ? "Deleted: it is not in the worktree" : undefined;
    // Found again by its path when chosen: the list may have been read again meanwhile.
    const show =
      onopen && files.some((f) => f.path === path)
        ? () => {
            const now = files.find((f) => f.path === path);
            if (now) onopen(now, files);
          }
        : undefined;
    openFileMenu(repoId, { path, notHere: notHere ?? deleted }, at, row, keyboard, show, undefined, historyAt);
  }

  function onContextMenu(e: MouseEvent) {
    const row = (e.target as Element).closest<HTMLElement>("[data-path]");
    if (!row?.dataset.path) return;
    e.preventDefault();
    menuAt(row, { x: e.clientX, y: e.clientY }, false);
  }

  function onRowClick(i: number) {
    if (!onopen) return;
    active = i;
    // A click that selected text is not one to open the file.
    if (window.getSelection()?.isCollapsed ?? true) onopen(files[i], files);
  }

  function moveTo(i: number) {
    active = Math.max(0, Math.min(files.length - 1, i));
    list?.querySelector(`#fl-${uid}-${active}`)?.scrollIntoView({ block: "nearest" });
  }

  /** Arrows move, Enter shows the changes; while they show they follow the keys. */
  function onKeydown(e: KeyboardEvent) {
    if (!onopen || files.length === 0 || e.metaKey || e.ctrlKey || e.altKey) return;
    const at = active < 0 ? 0 : Math.min(active, files.length - 1);
    if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      const row = list?.querySelector<HTMLElement>(`#fl-${uid}-${at}`);
      if (!row) return;
      e.preventDefault();
      const r = row.getBoundingClientRect();
      menuAt(row, { x: r.left + 24, y: r.bottom }, true);
      return;
    }
    const following = current !== null;
    switch (e.key) {
      case "ArrowDown":
        moveTo(active < 0 ? 0 : at + 1);
        break;
      case "ArrowUp":
        moveTo(active < 0 ? 0 : at - 1);
        break;
      case "Home":
        moveTo(0);
        break;
      case "End":
        moveTo(files.length - 1);
        break;
      case "Enter":
        if (e.isComposing) return;
        active = at;
        onopen(files[at], files);
        e.preventDefault();
        return;
      default:
        return;
    }
    e.preventDefault();
    if (following) onopen(files[active], files);
  }

  const STATUS_NAMES: Record<FileChange["status"], string> = {
    M: "Modified",
    A: "Added",
    D: "Deleted",
    R: "Renamed",
    C: "Copied",
    T: "Type changed",
  };

  /** "src/lib/a.ts" → ["a.ts", "src/lib"]. */
  function split(p: string): [string, string] {
    const i = p.lastIndexOf("/");
    return i < 0 ? [p, ""] : [p.slice(i + 1), p.slice(0, i)];
  }

  const binary = (f: FileChange) => f.additions === null && f.deletions === null;

  function rowTitle(f: FileChange): string {
    const p = f.oldPath === null ? f.path : `${f.oldPath} → ${f.path}`;
    const counts = binary(f) ? "binary" : `+${f.additions ?? 0} −${f.deletions ?? 0}`;
    return `${STATUS_NAMES[f.status]}: ${p} (${counts})`;
  }

  function rowLabel(f: FileChange): string {
    const p = visibleText(f.oldPath === null ? f.path : `${f.oldPath} to ${f.path}`);
    const counts = binary(f) ? "binary" : `${f.additions ?? 0} added, ${f.deletions ?? 0} deleted`;
    return `${STATUS_NAMES[f.status].toLowerCase()}, ${p}, ${counts}`;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<ul
  class="file-list"
  class:opens={onopen !== undefined}
  {id}
  role={onopen ? "listbox" : undefined}
  tabindex={onopen ? 0 : undefined}
  aria-label={label}
  aria-activedescendant={onopen && active >= 0 && active < files.length ? `fl-${uid}-${active}` : undefined}
  data-testid={listTestid}
  data-diff-list={diffList}
  bind:this={list}
  oncontextmenu={onContextMenu}
  onkeydown={onKeydown}
>
  {#each files as f, i (f.path)}
    {@const [name, folder] = split(f.path)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <li
      class="row"
      class:active={i === active}
      class:current={f.path === current}
      id="fl-{uid}-{i}"
      role={onopen ? "option" : undefined}
      aria-selected={onopen ? i === active : undefined}
      aria-current={f.path === current ? "true" : undefined}
      title={rowTitle(f)}
      aria-label={rowLabel(f)}
      data-path={f.path}
      data-status={f.status}
      data-testid={testid}
      onclick={() => onRowClick(i)}
      onpointerenter={() => onhover?.(f)}
    >
      <span class="name selectable" class:deleted={f.status === "D"} dir="auto">{visibleText(name)}</span>
      <span class="where selectable">
        {#if folder}<span class="folder" dir="auto">{visibleText(folder)}</span>{/if}
        {#if f.oldPath !== null}<span class="from" dir="auto">← {visibleText(f.oldPath)}</span>{/if}
      </span>
      {#if !binary(f)}
        <span class="counts" aria-hidden="true"><span class="add">+{f.additions ?? 0}</span><span class="del">−{f.deletions ?? 0}</span></span>
      {:else}
        <!-- As the commit details' list says it. -->
        <span class="counts binary" aria-hidden="true">binary</span>
      {/if}
      <span class="status s-{f.status}" aria-hidden="true">{f.status}</span>
    </li>
  {/each}
  {#if more > 0}
    <li class="more" data-testid={moreTestid}>and {groupDigits(more)} more</li>
  {/if}
</ul>

<style>
  .file-list {
    margin: 0;
    padding: 0 0 4px;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    padding: 0 10px 0 24px;
    font-size: var(--fs-sm);
    cursor: default;
  }

  .row:hover {
    background: var(--bg-hover);
  }

  .file-list.opens {
    outline: none;
  }

  .file-list.opens:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus-ring);
  }

  .file-list:focus-visible .row.active {
    background: var(--bg-selected);
  }

  /* The file whose changes show, where the graph is. */
  .row.current {
    background: var(--bg-selected);
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .row.current .name {
    font-weight: 600;
  }

  .name {
    flex: 0 1 auto;
    min-width: 2.5em;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    unicode-bidi: isolate;
  }

  .name.deleted {
    color: var(--text-muted);
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--danger) 55%, transparent);
  }

  .where {
    display: flex;
    gap: 6px;
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: var(--fs-xs);
    white-space: nowrap;
  }

  .folder,
  .from {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    unicode-bidi: isolate;
  }

  .counts {
    display: flex;
    gap: 5px;
    flex: none;
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .binary {
    color: var(--text-faint);
    font-family: var(--font-ui);
    font-style: italic;
  }

  .add {
    color: var(--success);
  }

  .del {
    color: var(--danger);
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

  /* The app's file colours (ChangedFiles, the commit list above): A green, M amber, D red, R blue. */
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

  .more {
    padding: 4px 12px 2px 24px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
</style>
