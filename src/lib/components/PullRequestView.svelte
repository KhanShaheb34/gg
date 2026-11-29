<!--
  A pull request in full, in the side panel's Pull request tab (a branch's open pull request)
  and on the Pull requests page (any of the user's, opened from its list); it reads and writes
  only through its PrSource, so it is one view in both places. Its state (Draft or
  Open, in the markers' colours), its number, "as of 14:05" when the list it comes from may be
  out of date, Open in browser and Copy link as named icons; its title in full, who opened it
  and when, base ← head (cut in the middle). Below it (read-only), what gh says of it now:
  where it stands for merging and its review decision (a status line), its description
  (PrDescription), its checks (PrChecks), the files it changes (PrFilesSection, read for the
  repository its page is on) and its comments (PrComments).

  Those are asked for while it shows (the core asks gh at most once every 10 s per pull
  request): when it first shows, when the user refreshes, after the list of pull requests
  reloads, after a push of its branch (and once more a little later, when the checks it
  started are there), and every 15 s while some check runs and the window is focused and
  visible; never otherwise. The first load shows placeholders of the sections' size; a reload
  keeps what is shown; a failed one keeps it too, marked as of when it was read, and says what
  went wrong in a few words (GitHub's rate limit, no connection, gh signed out…) with Retry,
  gh's own words under Details.

  The comments take what the user may write (prCompose.svelte.ts): a reply in a thread,
  resolving it, a comment on the conversation; their drafts are the source's (the side panel's
  PanelState, the page's own), so they stay through other tabs and other commits. Each sent, the details load again, the
  comments shown meanwhile.
-->
<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { formatDateLong, relativeTime, visibleText } from "../format";
  import { ghProblem, mergeWording, POLL_MS, prRepoOf, reviewWording, shouldPoll } from "../prDetails";
  import { app, windowState } from "../state/app.svelte";
  import { writesFor } from "../state/prCompose.svelte";
  import { detailsOf } from "../state/prDetails.svelte";
  import type { PrSource } from "../state/prSource.svelte";
  import { clock, copyLink } from "../state/prs.svelte";
  import type { PullRequest } from "../types";
  import MiddleText from "./MiddleText.svelte";
  import PrChecks from "./PrChecks.svelte";
  import PrComments from "./PrComments.svelte";
  import PrDescription from "./PrDescription.svelte";
  import PrFilesSection from "./PrFilesSection.svelte";
  import PrIcon from "./PrIcon.svelte";

  type Props = {
    /** Where it comes from: a repository's side panel, or the Pull requests page. */
    source: PrSource;
    pr: PullRequest;
    /** "as of 14:05" when the list it comes from may be out of date. */
    stale: string | null;
    /** A section after the files it changes. */
    more?: Snippet;
    /** Merged or closed, as the list last said (a pinned one): until its details say. */
    ended?: "merged" | "closed" | null;
  };

  let { source, pr, stale, more, ended = null }: Props = $props();
  const draft = $derived(pr.state === "draft");
  const key = $derived(source.key);
  /** As values, so only a change of them asks again (not each new snapshot they are read from). */
  const refresh = $derived(source.refresh);
  const pushedAt = $derived(source.pushed);
  /** As values: a new snapshot (or the same pull request in it, anew) changes neither. */
  const number = $derived(pr.number);
  /** This pull request's details: an answer for another is never shown here. */
  const entry = $derived(detailsOf(key, number));
  const details = $derived(entry?.data ?? null);
  const status = $derived(details ? mergeWording(details, pr.base) : null);
  /** Merged or closed, as gh says now (open: neither); while unknown or unread, as the list said. */
  const done = $derived(
    details?.state === "merged" || details?.state === "closed" ? details.state : details?.state === "open" ? null : ended,
  );
  const review = $derived(details ? reviewWording(details.review) : null);
  /** What the comments can write to this pull request, with the source's drafts. */
  const writes = $derived(writesFor(source.compose, source.target(number), (from) => source.showLog(from)));

  /** How often a running check is asked about again (tests may make it shorter). */
  function pollMs(): number {
    const override = (window as { __GG_PR_POLL_MS__?: number }).__GG_PR_POLL_MS__;
    return typeof override === "number" && override > 0 ? override : POLL_MS;
  }

  function load(background = false) {
    void source.load(number, background);
  }

  // Asked for when it shows (or its pull request changes), when the user refreshes, and after
  // the list reloads; not for any other change of the repository.
  $effect(() => {
    void number;
    void key;
    void refresh;
    untrack(() => load());
  });

  // After a push of its branch: at once, and once more when the checks it started are there.
  let seenPush = untrack(() => source.pushed);
  $effect(() => {
    const pushed = pushedAt;
    if (pushed === seenPush) return;
    seenPush = pushed;
    untrack(() => load());
    const later = setTimeout(() => load(true), pollMs());
    return () => clearTimeout(later);
  });

  // Every 15 s while a check runs, the tab shows it and the window is focused and visible.
  $effect(() => {
    const go = shouldPoll({
      pending: (details?.checksSummary.pending ?? 0) > 0,
      tabShown: true,
      focused: windowState.focused,
      visible: windowState.visible,
    });
    if (!go) return;
    const every = pollMs();
    // Back after a while (the window focused again): asked at once.
    if (Date.now() - untrack(() => entry?.askedAt ?? 0) >= every) untrack(() => load(true));
    const timer = setInterval(() => load(true), every);
    return () => clearInterval(timer);
  });

  /** The core's message without its lead ("Could not load the checks and comments: "), said by the line itself. */
  const reasonOf = (message: string) => message.replace(/^Could not load the checks and comments:\s*/, "");
  /** A failed load in a few words; gh's own under Details. */
  const problem = $derived(entry?.error ? (ghProblem(reasonOf(entry.error)) ?? (details ? "Could not refresh" : "Could not load")) : null);
  let showRaw = $state(false);
  /** When what is shown was read, once a reload has failed. */
  const readAt = $derived(details ? new Date(details.loadedAtMs).toTimeString().slice(0, 5) : null);

  /** The repository its page is on: its files are read there. */
  const repo = $derived(prRepoOf(pr.url));
  const filesRef = $derived(repo ? { ...repo, key: `${repo.host}/${repo.owner}/${repo.name}#${repo.number}`.toLowerCase() } : null);

  const openLink = (url: string) => source.openLink(url);
  const openPage = (url: string) => source.openPage(url);
</script>

<div class="pr-view" data-testid="pr-view">
  <section class="head" aria-label="Pull request #{pr.number}">
    <div class="meta">
      <span class="state" class:draft={draft && !done} class:merged={done === "merged"} class:closed={done === "closed"} data-testid="pr-state" data-state={done ?? (draft ? "draft" : "open")}>
        <PrIcon kind={done ?? (draft ? "draft" : "open")} size={12} />
        {done === "merged" ? "Merged" : done === "closed" ? "Closed" : draft ? "Draft" : "Open"}
      </span>
      <span class="number" data-testid="pr-number">#{pr.number}</span>
      {#if stale}
        <span class="stale" data-testid="pr-stale" title="The pull requests were last loaded then: refresh to load them again">{stale}</span>
      {/if}
      <span class="actions">
        <button
          class="icon-btn small"
          type="button"
          aria-label="Open in browser"
          title="Open in browser"
          data-pr-focus
          data-testid="pr-open"
          onclick={() => source.openPage(pr.url)}
        >
          <!-- A box with an arrow out of its corner: open elsewhere. -->
          <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M9.5 2.5h4v4M13.5 2.5 8 8M12 9.5v3a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h3"
              fill="none"
              stroke="currentColor"
              stroke-width="1.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <button class="icon-btn small" type="button" aria-label="Copy link" title="Copy link" data-testid="pr-copy" onclick={(e) => void copyLink(pr.url, e.currentTarget)}>
          <!-- Two links of a chain: a link. -->
          <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M6.8 9.2a2.6 2.6 0 0 0 3.7 0l2.3-2.3a2.6 2.6 0 0 0-3.7-3.7l-.8.8M9.2 6.8a2.6 2.6 0 0 0-3.7 0L3.2 9.1a2.6 2.6 0 0 0 3.7 3.7l.8-.8"
              fill="none"
              stroke="currentColor"
              stroke-width="1.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </span>
    </div>
    <h2 class="title selectable" data-testid="pr-view-title">{visibleText(pr.title)}</h2>
    {#if details?.author || details?.createdAtMs}
      <p class="byline" data-testid="pr-byline">
        {#if details.author}by <span class="who">{details.author}</span>{#if details.authorIsBot}<span class="bot">bot</span>{/if}{/if}{#if details.author && details.createdAtMs}<span class="sep" aria-hidden="true">·</span>{/if}{#if details.createdAtMs}<span
            title={formatDateLong(Math.floor(details.createdAtMs / 1000), app.settings.dateFormat)}>opened {relativeTime(details.createdAtMs, Math.max(clock.now, details.loadedAtMs))}</span
          >{/if}
      </p>
    {/if}
    <p class="flow" data-testid="pr-flow" aria-label="Into {pr.base} from {pr.head}">
      <MiddleText class="ref base" text={pr.base} keep={10} />
      <span class="arrow" aria-hidden="true">←</span>
      <MiddleText class="ref" text={pr.head} keep={14} />
    </p>
  </section>
  <div class="rest" data-testid="pr-details" aria-busy={entry?.loading ?? true}>
    {#if entry?.error}
      <div class="failed" role="status" data-testid="pr-details-failed">
        <p class="failed-line">
          <span class="failed-text" data-testid="pr-details-problem">{problem}{#if details && readAt}<span class="as-of" data-testid="pr-details-stale">{` · showing what was read at ${readAt}`}</span>{/if}</span>
          <button class="link-btn" type="button" aria-expanded={showRaw} data-testid="pr-details-raw-toggle" onclick={() => (showRaw = !showRaw)}>Details</button>
          <button class="retry" type="button" data-testid="pr-details-retry" disabled={entry.loading} onclick={() => load()}>Retry</button>
        </p>
        {#if showRaw}
          <pre class="raw selectable" data-testid="pr-details-raw">{reasonOf(entry.error)}</pre>
        {/if}
      </div>
    {/if}
    {#if details && status}
      <div class="status" data-testid="pr-status">
        <span class="chip {status.tone}" data-testid="pr-merge-status"><span class="chip-dot" aria-hidden="true"></span>{status.text}</span>
        {#if review}<span class="chip {review.tone}" data-testid="pr-review">{review.text}</span>{/if}
      </div>
      <PrDescription body={details.body} id="{key}#{number}" url={pr.url} onlink={openLink} onpage={openPage} />
      <PrChecks id="{key}#{number}" checks={details.checks} summary={details.checksSummary} now={Math.max(clock.now, details.loadedAtMs)} onlink={openLink} />
      {#if filesRef}<PrFilesSection pr={filesRef} refresh={refresh} diffHost={source.diffHost} />{/if}
      {#if more}{@render more()}{/if}
      <div class="divider" aria-hidden="true"></div>
      <PrComments {details} dateFormat={app.settings.dateFormat} now={clock.now} onpage={openPage} onlink={openLink} {writes} />
    {:else if !entry?.error}
      <!-- The first load: the sections' outline, as tall as they will start. -->
      <div class="skeleton" aria-hidden="true" data-testid="pr-details-loading">
        <div class="status"><span class="bone chip-bone"></span></div>
        <div class="bone-head"><span class="bone w-40"></span><span class="bone w-90 end"></span></div>
        <div class="bone-head"><span class="bone w-60"></span></div>
        <div class="bone-card"><span class="bone w-50"></span><span class="bone w-full"></span><span class="bone w-70"></span></div>
        <div class="bone-card"><span class="bone w-50"></span><span class="bone w-full"></span><span class="bone w-40"></span></div>
      </div>
      <span class="sr-only" role="status">Loading the checks and comments…</span>
    {/if}
    {#if entry?.error && !(details && status)}
      <!-- The details could not be read: the files have their own read (and Retry). -->
      {#if filesRef}<PrFilesSection pr={filesRef} refresh={refresh} diffHost={source.diffHost} />{/if}
      {#if more}{@render more()}{/if}
    {/if}
  </div>
</div>

<style>
  .pr-view {
    /* Its width decides how the buttons sit (below). */
    container: pr-view / inline-size;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .head {
    display: flex;
    flex-direction: column;
    flex: none;
    gap: 6px;
    padding: 12px 12px 14px;
    border-bottom: 1px solid var(--border);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 20px;
  }

  /* The marker's colours (PrChip): open in the success tint, a draft hollow and quiet. */
  .state {
    --pr: var(--success);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    height: 20px;
    padding: 0 7px 0 6px;
    border: 1px solid color-mix(in srgb, var(--pr) 32%, transparent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--pr) 9%, var(--bg));
    color: var(--text);
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 18px;
  }

  .state :global(svg) {
    display: block;
    flex: none;
    color: color-mix(in srgb, var(--pr) 85%, var(--text));
  }

  .state.draft {
    border-style: dashed;
    border-color: var(--border-strong);
    background: transparent;
    color: var(--text-muted);
  }

  .state.draft :global(svg) {
    color: var(--text-faint);
  }

  .state.merged {
    --pr: var(--info);
  }

  .state.closed {
    --pr: var(--danger);
  }

  .number {
    flex: none;
    color: var(--text-muted);
    font-size: var(--fs-sm);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .stale {
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    color: var(--text-faint);
    font-size: var(--fs-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    margin: 2px 0 0;
    color: var(--text);
    font-size: var(--fs);
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .flow {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    margin: 0;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
  }

  .flow :global(.ref) {
    flex: 0 1 auto;
    min-width: 0;
  }

  .flow :global(.base) {
    flex-shrink: 2;
  }

  .arrow {
    flex: none;
    color: var(--text-faint);
    font-family: var(--font-ui);
  }

  /* Open in browser and Copy link: named icons at the end of the first line. */
  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
    margin-left: auto;
  }

  .stale + .actions {
    margin-left: 4px;
  }

  .actions .icon-btn {
    width: 24px;
    height: 24px;
  }

  /* Who opened it and when, quiet, under the title. */
  .byline {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 5px;
    margin: 0;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }

  .byline .who {
    color: var(--text);
    font-weight: 600;
  }

  .byline .bot {
    margin-left: 4px;
    padding: 0 4px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    font-size: 10px;
    font-weight: 600;
  }

  .byline .sep {
    color: var(--text-faint);
  }

  .rest {
    display: flex;
    flex-direction: column;
    flex: 1 0 auto;
    min-width: 0;
  }

  /* Each section as tall as what it holds: the view scrolls, never squeezes them. */
  .rest > :global(*) {
    flex: none;
  }

  /* Where it stands for merging, and its review decision: status, not buttons. */
  .status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: 40px;
    padding: 9px 12px 8px;
  }

  .chip {
    --tone: var(--text-faint);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 9px 0 8px;
    border: 1px solid color-mix(in srgb, var(--tone) 30%, transparent);
    border-radius: 11px;
    background: color-mix(in srgb, var(--tone) 8%, var(--bg));
    color: var(--text);
    font-size: var(--fs-xs);
    font-weight: 600;
    white-space: nowrap;
  }

  .chip.success {
    --tone: var(--success);
  }

  .chip.warning {
    --tone: var(--warning);
  }

  .chip.danger {
    --tone: var(--danger);
  }

  .chip.neutral {
    border-color: var(--border-strong);
    background: transparent;
    color: var(--text-muted);
  }

  .chip-dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--tone);
  }

  .divider {
    flex: none;
    height: 1px;
    margin: 4px 12px 6px;
    background: var(--border);
  }

  .failed {
    min-width: 0;
    margin: 8px 12px 0;
    padding: 5px 6px 5px 10px;
    border: 1px solid color-mix(in srgb, var(--danger) 30%, var(--border));
    border-radius: var(--radius);
    background: var(--danger-tint);
    color: var(--text);
    font-size: var(--fs-xs);
  }

  .failed-line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0;
  }

  /* A few words: they wrap rather than being cut. */
  .failed-text {
    flex: 1 1 auto;
    min-width: 0;
    font-weight: 600;
  }

  .as-of {
    color: var(--text-muted);
    font-weight: 400;
  }

  .link-btn {
    flex: none;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: var(--fs-xs);
    font-weight: 550;
  }

  .link-btn:hover {
    text-decoration: underline;
  }

  .link-btn:focus-visible,
  .retry:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  /* gh's own words, as it said them. */
  .raw {
    max-height: 140px;
    margin: 6px 0 2px;
    overflow: auto;
    color: var(--text-muted);
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .retry {
    flex: none;
    height: 22px;
    padding: 0 9px;
    border: 1px solid var(--border-strong);
    border-radius: 5px;
    background: var(--bg);
    color: var(--text);
    font-size: var(--fs-xs);
    font-weight: 550;
  }

  .retry:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .retry:disabled {
    color: var(--text-faint);
  }

  /* Placeholders of the sections' size while they first load: still, quiet. */
  .skeleton {
    display: flex;
    flex-direction: column;
  }

  .bone {
    display: block;
    height: 9px;
    border-radius: 5px;
    background: var(--bg-hover);
  }

  .chip-bone {
    width: 104px;
    height: 22px;
    border-radius: 11px;
  }

  .bone-head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 12px 0 28px;
  }

  .bone-card {
    display: flex;
    flex-direction: column;
    gap: 9px;
    margin: 4px 10px 4px;
    padding: 11px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .w-40 {
    width: 40px;
  }

  .w-50 {
    width: 50%;
  }

  .w-60 {
    width: 60px;
  }

  .w-70 {
    width: 70%;
  }

  .w-90 {
    width: 90px;
  }

  .w-full {
    width: 100%;
  }

  .end {
    margin-left: auto;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
