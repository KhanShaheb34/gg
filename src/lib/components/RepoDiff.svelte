<!--
  A repository tab's diff view, over its graph while it is open (DiffView). A worktree's file
  is read again, keeping what is shown, when the repository's state moves (as the Commit tab's
  list is) or the worktree's files change on disk, at most every 150 ms, and when the tab is
  shown again. A commit's file goes once another commit is selected; a worktree's once the
  Commit tab holds another worktree.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { onEvent } from "../ipc";
  import { closeDiff, diffOf, loadDiff } from "../state/diff.svelte";
  import type { RepoView } from "../state/repo.svelte";
  import { commitPath } from "../state/worktrees.svelte";
  import DiffView from "./DiffView.svelte";

  let { view }: { view: RepoView } = $props();

  const diff = $derived(diffOf(view.repoId));

  let timer: ReturnType<typeof setTimeout> | undefined;
  function soon() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (diff.origin?.kind === "worktree" && diff.file) void loadDiff(diff, true);
    }, 150);
  }

  $effect(() => {
    void view.snapshot.seq;
    untrack(() => {
      if (diff.origin?.kind === "worktree" && diff.file) soon();
    });
    return () => clearTimeout(timer);
  });

  $effect(() =>
    onEvent<{ repoId: number; worktree: string }>("worktree-touched", (p) => {
      const o = diff.origin;
      if (p.repoId === view.repoId && o?.kind === "worktree" && o.worktree === p.worktree) soon();
    }),
  );

  $effect(() => {
    const o = diff.origin;
    if (o?.kind === "commit" && view.selectedHash !== o.commit) untrack(() => closeDiff(diff));
    else if (o?.kind === "worktree" && commitPath(view) !== o.worktree) untrack(() => closeDiff(diff));
  });

  function focusGraph() {
    document.querySelector<HTMLElement>('#repo-panel [role="grid"]')?.focus({ preventScroll: true });
  }
</script>

{#if diff.open}
  <DiffView state={diff} fallbackFocus={focusGraph} />
{/if}
