<!--
  The toast stack, bottom right, above the status bar. Each notice is a headline (what
  happened, in a few words) and, when there is one, a quieter line under it (the one detail
  worth having, or what to do next), names set off as chips and cut in the middle when long;
  what is read out is the two as one sentence. Success and info toasts leave after 4 s and
  errors after 10 s (10 s too for any with buttons); hovering the stack, or keyboard focus
  inside it, holds them all. A persistent one stays until dismissed or one of its buttons is
  used; one that offers what to do next after an operation (`until`) also goes once a later
  operation runs there. Its buttons follow the text; a folded detail (git's own text) opens
  below. F6 moves the focus to the newest one; Tab reaches the stack after the page. The same
  notice again is one notice, newest, with how many times ("×3"); at most three show
  (app.svelte.ts).
-->
<script lang="ts">
  import { homeInText, visibleText } from "../format";
  import { compact, headline, partsOf, shape, spoken } from "../notice";
  import { app, dismissToast, type Toast, type ToastAction } from "../state/app.svelte";
  import { findRepoView } from "../state/repo.svelte";
  import NoticeText from "./NoticeText.svelte";

  const LIFETIME_MS = { success: 4_000, info: 4_000, error: 10_000 } as const;
  const WITH_BUTTONS_MS = 10_000;

  let hovered = $state(false);
  let focused = $state(false);
  const held = $derived(hovered || focused);
  let stack: HTMLDivElement;

  // A focused toast that goes (dismissed) takes the focus with it, without a focusout.
  $effect(() => {
    void app.toasts.length;
    if (focused && !stack.contains(document.activeElement)) focused = false;
  });
  // A notice offering what to do after an operation goes once a later one runs there.
  $effect(() => {
    for (const toast of app.toasts) {
      if (!toast.until) continue;
      const op = findRepoView(toast.until.repoId)?.snapshot.op;
      if (op && op.id > toast.until.opId) dismissToast(toast.id);
    }
  });
  // One whose offer depends on the repository's state goes once that no longer holds (a
  // Skip once git has moved on).
  $effect(() => {
    for (const toast of app.toasts) if (toast.holds && !toast.holds()) dismissToast(toast.id);
  });

  /** Toasts whose folded detail is open. */
  let unfolded: Set<number> = $state(new Set());

  /** Removes `toast` once it has been shown, unhovered, for its lifetime. */
  function expire(_node: HTMLElement, toast: Toast) {
    if (toast.persistent) return;
    let left: number = toast.actions?.length ? WITH_BUTTONS_MS : LIFETIME_MS[toast.kind];
    let started = Date.now();
    let timer: ReturnType<typeof setTimeout> | null = null;
    const run = () => {
      started = Date.now();
      timer = setTimeout(() => dismissToast(toast.id), left);
    };
    const pause = () => {
      if (timer === null) return;
      clearTimeout(timer);
      timer = null;
      left -= Date.now() - started;
    };
    $effect(() => {
      if (held) pause();
      else run();
      return pause;
    });
  }

  function press(toast: Toast, action: ToastAction) {
    if (!action.keepOpen) dismissToast(toast.id);
    void action.run();
  }

  function toggleDetail(id: number) {
    const next = new Set(unfolded);
    if (!next.delete(id)) next.add(id);
    unfolded = next;
  }
</script>

<div
  class="stack"
  bind:this={stack}
  role="region"
  aria-label="Notifications"
  data-notices
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
  onfocusin={() => (focused = true)}
  onfocusout={(e) => (focused = e.currentTarget.contains(e.relatedTarget as Node | null))}
>
  {#each app.toasts as toast (toast.id)}
    {@const said = shape(toast.message, toast.note)}
    {@const oneLine = { title: compact(said.title, "title"), note: compact(said.note, "note") }}
    <div class="toast {toast.kind}" role={toast.kind === "error" ? "alert" : "status"} data-toast-id={toast.id} use:expire={toast}>
      <span class="icon" aria-hidden="true">
        {#if toast.kind === "error"}
          <svg width="16" height="16" viewBox="0 0 16 16">
            <circle cx="8" cy="8" r="6.5" fill="currentColor" />
            <path d="M8 4.6v4.2" stroke="var(--bg-elevated)" stroke-width="1.6" stroke-linecap="round" />
            <circle cx="8" cy="11.2" r="0.95" fill="var(--bg-elevated)" />
          </svg>
        {:else if toast.kind === "success"}
          <svg width="16" height="16" viewBox="0 0 16 16">
            <circle cx="8" cy="8" r="6.5" fill="currentColor" />
            <path d="m5.2 8.2 1.9 1.9 3.8-4" fill="none" stroke="var(--bg-elevated)" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        {:else}
          <svg width="16" height="16" viewBox="0 0 16 16">
            <circle cx="8" cy="8" r="6.5" fill="currentColor" />
            <path d="M8 7.2v4.2" stroke="var(--bg-elevated)" stroke-width="1.6" stroke-linecap="round" />
            <circle cx="8" cy="4.8" r="0.95" fill="var(--bg-elevated)" />
          </svg>
        {/if}
      </span>
      <div class="body selectable">
        <!-- Read out as one sentence; the chips (whose cut names are painted) are for the eye. -->
        <p class="spoken">{visibleText(homeInText(spoken(said.title, said.note), app.homeDir))}{(toast.count ?? 1) > 1 ? ` (${toast.count} times)` : ""}</p>
        <p class="message" class:compact={oneLine.title} aria-hidden="true">
          <NoticeText line={headline(said.title)} compact={oneLine.title} />{#if (toast.count ?? 1) > 1}<span class="times" data-testid="toast-count">×{toast.count}</span>{/if}
        </p>
        {#if partsOf(said.note).length > 0}
          <p class="note" class:compact={oneLine.note} class:whole={toast.persistent} aria-hidden="true"><NoticeText line={said.note} compact={oneLine.note} /></p>
        {/if}
        {#if toast.detail && !toast.foldDetail}
          <p class="detail mono"><bdi>{toast.detail}</bdi></p>
        {/if}
        {#if toast.actions?.length || toast.link || (toast.detail && toast.foldDetail)}
          <!-- Buttons and links wrap as two groups, never one of them alone. -->
          <div class="row">
            {#if toast.actions?.length}
              <span class="group">
                {#each toast.actions as action, i (i)}
                  <button class="action" class:danger={action.danger} onclick={() => press(toast, action)}
                    >{action.label}</button
                  >
                {/each}
              </span>
            {/if}
            {#if (toast.detail && toast.foldDetail) || toast.link}
            <span class="group">
            {#if toast.detail && toast.foldDetail}
              <button
                class="link"
                aria-expanded={unfolded.has(toast.id)}
                onclick={() => toggleDetail(toast.id)}
              >
                <svg class="chevron" width="8" height="8" viewBox="0 0 8 8" aria-hidden="true">
                  <path d="M2.5 1.5 5.5 4l-3 2.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                Details
              </button>
            {/if}
            {#if toast.link}
              {@const link = toast.link}
              <button class="link" onclick={() => press(toast, link)}>{link.label}</button>
            {/if}
            </span>
            {/if}
          </div>
          {#if toast.detail && toast.foldDetail && unfolded.has(toast.id)}
            <pre class="output selectable">{toast.detail}</pre>
          {/if}
        {/if}
      </div>
      <button class="dismiss hit-24" aria-label="Dismiss notification" onclick={() => dismissToast(toast.id)}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M2 2l6 6M8 2L2 8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  {/each}
</div>

<style>
  .stack {
    position: fixed;
    /* Beside the side panel, docked or over the graph (it sets --side-w), never over its
       buttons (Commit). */
    right: calc(16px + var(--side-w, 0px));
    /* Above the status bar (it sets --status-h), and above the command log while it is open
       (it sets --log-h), so it never hides the entry a notice's Show log went to. */
    bottom: calc(12px + var(--status-h, 0px) + var(--log-h, 0px));
    z-index: 50;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    width: min(380px, calc(100vw - 32px - var(--side-w, 0px)));
    pointer-events: none;
  }

  .toast {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) 20px;
    align-items: start;
    gap: 10px;
    width: 100%;
    padding: 11px 10px 11px 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
    pointer-events: auto;
    animation: enter 180ms var(--ease);
  }

  .icon {
    padding-top: 1px;
    color: var(--accent);
  }

  .error .icon {
    color: var(--danger);
  }

  .success .icon {
    color: var(--success);
  }

  .icon svg {
    display: block;
  }

  /* What is read out: there for screen readers, not drawn. */
  .spoken {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* The headline: a few words, the one line that is read at a glance. */
  .message {
    font-weight: 600;
    line-height: 18px;
    overflow-wrap: break-word;
  }

  /* The line under it: quieter, at most four lines (all of it is read out); all of it in a
     notice that stays until dismissed, which is there to be read. */
  .note {
    display: -webkit-box;
    margin-top: 2px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--fs-sm);
    line-height: 18px;
    overflow-wrap: break-word;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }

  .note.whole:not(.compact) {
    display: block;
    -webkit-line-clamp: none;
    line-clamp: none;
  }

  /* The same notice again: how many times, quietly, after its headline. */
  .times {
    flex: none;
    margin-left: 6px;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--bg-hover);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .detail {
    display: -webkit-box;
    margin-top: 4px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--fs-xs);
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 6;
    line-clamp: 6;
  }

  /* A short line of names stays one line: its long names give way, cut in the middle (each
     from as much of the room as is left, at most its whole length), the longest the most;
     its words and short names never do. When even those, with the long names cut to a few
     characters, are wider than the line, it wraps between its parts rather than clip one. */
  .compact {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    min-width: 0;
    overflow: hidden;
    white-space: pre;
  }

  .compact > :global(*) {
    flex: none;
  }

  .compact > :global(.fit) {
    flex: 1 1 0;
    min-width: min(6em, 100%);
    max-width: max-content;
  }

  .compact > :global(.fit.short) {
    flex: none;
    min-width: 0;
    max-width: 100%;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    margin-top: 9px;
  }

  .group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  /* A button's label is never broken over lines: the row wraps instead. */
  .action {
    max-width: 100%;
    overflow: hidden;
    padding: 3px 10px;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: var(--fs-sm);
    font-weight: 500;
  }

  .action:hover {
    background: var(--bg-hover);
  }

  .action:active {
    background: var(--bg-pressed);
  }

  .action.danger {
    border-color: color-mix(in srgb, var(--danger) 45%, var(--border-strong));
    color: var(--danger);
  }

  .action.danger:hover {
    background: var(--danger-tint);
  }

  /* Quieter than a button: text in the accent colour. */
  .link {
    display: inline-flex;
    white-space: nowrap;
    align-items: center;
    gap: 4px;
    padding: 3px 4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--accent);
    font-size: var(--fs-sm);
    font-weight: 500;
  }

  .link:hover {
    background: var(--bg-hover);
  }

  .chevron {
    transition: transform 120ms var(--ease);
  }

  .link[aria-expanded="true"] .chevron {
    transform: rotate(90deg);
  }

  .output {
    max-height: 180px;
    margin: 6px 0 0;
    padding: 7px 9px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field-bg);
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    unicode-bidi: isolate;
  }

  .dismiss {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-faint);
  }

  .dismiss:hover {
    background: var(--bg-hover);
    color: var(--text);
  }

  .dismiss:active {
    background: var(--bg-pressed);
  }

  @keyframes enter {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
</style>
