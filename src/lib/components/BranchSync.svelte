<!--
  In the toolbar, just before Fetch, always in the same place: how the current branch stands
  with its upstream, as its label in the graph shows it (↑ ahead, ↓ behind), each count a
  button. ↓ pulls the current branch as its menu's Pull does; ↑ pushes it to its upstream as
  Push does (to an upstream of another name, through the Push dialog, which names where it
  goes). A count of 0 stays, quiet: nothing to push says so, a pull still fetches first. A
  branch with no upstream offers Publish there instead, through the Push dialog (as its
  menu's Push). A repository with no remote at all offers Publish to GitHub instead (the
  Create repository dialog: made there through gh, as its origin). ⌘⇧↑ and ⌘⇧↓ (Ctrl
  elsewhere) do the same. Nothing shows when HEAD is detached. While an action runs in the
  repository they wait (the counts are about to change). See branchSync.ts.
-->
<script lang="ts">
  import { branchSync, publishToGitHub } from "../branchSync";
  import { isMac } from "../platform";
  import { runSync, syncSending } from "../state/branchSync.svelte";
  import type { RepoView } from "../state/repo.svelte";

  let { view }: { view: RepoView } = $props();

  const PUSH_KEYS = isMac() ? "⌘⇧↑" : "Ctrl+Shift+↑";
  const PULL_KEYS = isMac() ? "⌘⇧↓" : "Ctrl+Shift+↓";

  const sync = $derived(branchSync(view.snapshot));
  /** No remote at all: Publish to GitHub. */
  const github = $derived(sync === null ? publishToGitHub(view.snapshot) : null);
  /**
   * A click sent, until its outcome: the core's snapshot shows the operation running a moment
   * later, and a second click meanwhile must not send it again.
   */
  const sending = $derived(syncSending[view.repoId] ?? null);

  const tip = (title: string, keys: string, ...more: (string | null | undefined)[]) =>
    [`${title} (${keys})`, ...more.filter(Boolean)].join("\n");
  const count = (n: number) => (n > 999 ? "999+" : String(n));
</script>

{#if sync}
  <div
    class="sync"
    class:level={sync.publish === null && (sync.push?.count ?? 0) === 0 && (sync.pull?.count ?? 0) === 0}
    role="group"
    aria-label={sync.upstream ? `Sync ${sync.branch} with ${sync.upstream}` : `Publish ${sync.branch}`}
    data-testid="branch-sync"
  >
    {#if sync.publish}
      {@const p = sync.publish}
      <button
        class="part publish"
        data-testid="sync-publish"
        aria-label={p.title}
        aria-disabled={!!p.disabledReason}
        title={tip(p.title, PUSH_KEYS, "It has no upstream yet: choose the remote it goes to.", p.disabledReason)}
        onclick={() => void runSync(view, "push")}
      >
        <!-- An arrow up: out to the remote. -->
        <svg width="10" height="12" viewBox="0 0 10 12" aria-hidden="true">
          <path d="M5 10.6V1.9M1.7 5.1 5 1.8l3.3 3.3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span>Publish</span>
      </button>
    {/if}
    {#if sync.push}
      {@const p = sync.push}
      {@const off = !!p.disabledReason || sending !== null}
      <button
        class="part"
        class:zero={p.count === 0}
        data-testid="sync-push"
        aria-label={p.title}
        aria-disabled={off}
        aria-busy={sending === "push"}
        title={tip(p.title, PUSH_KEYS, p.note, p.disabledReason)}
        onclick={() => void runSync(view, "push")}
      >
        <!-- An arrow up: out to the remote. -->
        <svg width="10" height="12" viewBox="0 0 10 12" aria-hidden="true">
          <path d="M5 10.6V1.9M1.7 5.1 5 1.8l3.3 3.3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span class="count">{count(p.count)}</span>
      </button>
    {/if}
    {#if sync.pull}
      {@const p = sync.pull}
      {@const off = !!p.disabledReason || sending !== null}
      <button
        class="part"
        class:zero={p.count === 0}
        data-testid="sync-pull"
        aria-label={p.title}
        aria-disabled={off}
        aria-busy={sending === "pull"}
        title={tip(p.title, PULL_KEYS, p.count === 0 ? "Nothing new as of the last fetch: a pull fetches first." : null, p.disabledReason)}
        onclick={() => void runSync(view, "pull")}
      >
        <!-- An arrow down: in from the remote. -->
        <svg width="10" height="12" viewBox="0 0 10 12" aria-hidden="true">
          <path d="M5 1.4v8.7M1.7 6.9 5 10.2l3.3-3.3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span class="count">{count(p.count)}</span>
      </button>
    {/if}
  </div>
{:else if github}
  <div class="sync" role="group" aria-label={github.title} data-testid="branch-sync">
    <button
      class="part publish"
      data-testid="sync-publish-github"
      aria-label={github.title}
      aria-disabled={!!github.disabledReason}
      title={tip(github.title, PUSH_KEYS, "This repository has no remote: create one on GitHub, through gh, as its origin.", github.disabledReason)}
      onclick={() => void runSync(view, "push")}
    >
      <!-- An arrow up: out to the remote. -->
      <svg width="10" height="12" viewBox="0 0 10 12" aria-hidden="true">
        <path d="M5 10.6V1.9M1.7 5.1 5 1.8l3.3 3.3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <span>Publish to GitHub</span>
    </button>
  </div>
{/if}

<style>
  /* A quiet accent pill, as tall as the running operation's: something to do. Centred on the
     icon buttons beside it; it keeps its width (the toolbar is never squeezed: the repository's
     name and path give way). */
  .sync {
    display: inline-flex;
    align-items: stretch;
    flex: none;
    height: 24px;
    margin: 0 2px 0 4px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--accent) 11%, transparent);
    color: var(--accent);
    font-size: var(--fs-sm);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    white-space: nowrap;
    animation: sync-in 140ms var(--ease);
  }

  .part {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 8px 0 7px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: inherit;
    font: inherit;
    line-height: 1;
    transition:
      background-color 80ms linear,
      color 80ms linear;
  }

  /* Both counts: each half rounded on its outer side only, a hairline between them. */
  .part + .part {
    position: relative;
    padding-left: 6px;
  }

  .part:has(+ .part) {
    padding-right: 6px;
    border-radius: 12px 0 0 12px;
  }

  .part + .part {
    border-radius: 0 12px 12px 0;
  }

  .part + .part::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1px;
    background: color-mix(in srgb, var(--accent) 30%, transparent);
  }

  .part:hover {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  .part:active {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
  }

  .part[aria-disabled="true"] {
    background: transparent;
    color: color-mix(in srgb, var(--accent) 55%, transparent);
  }

  .part.zero[aria-disabled="true"],
  .sync.level .part[aria-disabled="true"] {
    color: var(--text-faint);
  }

  .part[aria-busy="true"] {
    cursor: progress;
  }

  .part svg {
    display: block;
    flex: none;
  }

  .count {
    letter-spacing: -0.01em;
  }

  /* Level with its upstream: the pill quiet, no accent; a count of 0 quiet in any pill. */
  .sync.level {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--text-muted);
  }

  .part.zero {
    color: var(--text-muted);
    font-weight: 500;
  }

  .sync.level .part:hover {
    background: var(--bg-hover);
  }

  .sync.level .part + .part::before {
    background: var(--border);
  }

  .publish {
    gap: 4px;
    padding: 0 10px 0 8px;
    font-weight: 600;
  }

  @keyframes sync-in {
    from {
      opacity: 0;
    }
  }
</style>
