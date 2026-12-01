<!--
  Create a repository on GitHub for this one, which has no origin: through gh (as pull
  requests are), never with a token of gg's. The owner (the signed-in account, else one of the
  organisations gh says it can create repositories in; the host too when gh is signed in to
  more than one), the name (the folder's, made valid; GitHub's rules said as it is typed),
  Private (to begin with) or Public, a description, and whether to push the branch checked out.
  The focus starts in the name; Enter creates, Esc cancels.

  While it works: the step (Creating…, then Pushing… with git's progress), and Stop. Done, the
  dialog closes and a notice offers the page; the repository has its origin at once (the Pull
  request tab, Push/Pull and the graph's remote branches follow). A failure stays here, plainly,
  beside the field it is about (a name GitHub has, an owner that may not), or in a box with
  what to do; made but not pushed, it says the repository exists and offers the push again.
-->
<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { readProgress } from "../../clone";
  import { visibleText } from "../../format";
  import { api, CoreError, onEvent } from "../../ipc";
  import { shown } from "../../menus/common";
  import {
    checkDescription,
    checkRepoName,
    createRepoReason,
    folderName,
    OWNERS_PROBLEM,
    ownersOf,
    pageOf,
    pushable,
    REMOTE,
    suggestRepoName,
  } from "../../repoCreate";
  import { notify, showLog } from "../../state/app.svelte";
  import { openExternal } from "../../state/editor";
  import { runOp } from "../../state/ops.svelte";
  import { copyLink } from "../../state/prs.svelte";
  import type { RepoView } from "../../state/repo.svelte";
  import { loadOwners, owners } from "../../state/repoCreate.svelte";
  import type { InputField, Notice, OpOutcome, OpProgress, OpRequest } from "../../types";
  import Dialog from "../Dialog.svelte";
  import NoticeText from "../NoticeText.svelte";
  import Segmented from "../Segmented.svelte";

  let { view, close }: { view: RepoView; close: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const repoId = view.repoId;
  const uid = `create-${Math.random().toString(36).slice(2, 8)}`;
  const snap = $derived(view.snapshot);

  // --- Where it goes ------------------------------------------------------------------------
  /** The hosts whose accounts are known (github.com first). */
  const hosts = $derived(owners.hosts ?? []);
  const signedIn = $derived(hosts.filter((h) => h.login !== null));
  let hostName = $state("github.com");
  const host = $derived(hosts.find((h) => h.host === hostName));
  const ownerList = $derived(ownersOf(host));
  let owner = $state("");
  // The signed-in account to begin with (and again when the host changes, or the accounts come).
  // Never while it works, nor once made: what was sent stays shown; reconciled after.
  $effect(() => {
    const list = ownerList;
    if (running || created !== null) return;
    if (!untrack(() => list.includes(owner))) owner = list[0] ?? "";
  });
  $effect(() => {
    const first = signedIn[0]?.host;
    if (running || created !== null) return;
    if (first && !untrack(() => signedIn.some((h) => h.host === hostName))) hostName = first;
  });

  // svelte-ignore state_referenced_locally
  let name = $state(suggestRepoName(folderName(view.snapshot.rootPath)));
  let nameTouched = $state(false);
  let isPrivate = $state(true);
  let description = $state("");
  // svelte-ignore state_referenced_locally
  const canPush = pushable(view.snapshot);
  let push = $state(canPush.why === null);

  const nameProblem = $derived(checkRepoName(name));
  const descriptionProblem = $derived(checkDescription(description));

  // --- Working ------------------------------------------------------------------------------
  let running = $state(false);
  let step = $state("");
  let progressLine = $state("");
  const progress = $derived(readProgress(progressLine));
  /** The running operation's id (to stop it), once known; a Stop asked before then waits for it. */
  let opId: number | null = null;
  let stopWanted = false;
  /** The title the running operation has in the snapshot (its id is taken from there too). */
  let expectedTitle: string | null = null;

  /** Takes `id` as the running operation's, and sends a Stop asked for before it was known. */
  function bind(id: number) {
    if (opId !== null) return;
    opId = id;
    if (stopWanted) void api.stopOp(repoId, id).catch(() => {});
  }

  // The operation as the snapshot publishes it (a retried push says no step of its own).
  $effect(() => {
    const op = snap.op;
    if (running && op !== null && op.title === expectedTitle) bind(op.id);
  });
  /** The core's answer about one field: shown beside it until it is edited. */
  let fieldProblem = $state<{ field: InputField; title: Notice["title"]; note: Notice["note"] } | null>(null);
  /** A failure that is about no one field: what happened, what to do, gh's or git's words. */
  let failure = $state<{
    title: Notice["title"];
    note: Notice["note"];
    detail: string | null;
    link: { label: string; url: string } | null;
    logFrom: number;
  } | null>(null);
  /** Made on GitHub, the push not done: only the push is left (Retry push). */
  let created = $state<{ repo: string; url: string; branch: string } | null>(null);
  /** It has an origin now (made elsewhere meanwhile): nothing to do here. */
  const already = $derived(created === null && !running ? createRepoReason(snap) : undefined);

  const repo = $derived(`${owner}/${name}`);
  const valid = $derived(
    !running &&
      (created !== null ||
        (already === undefined && owner !== "" && nameProblem === null && descriptionProblem === null && fieldProblem === null)),
  );
  const primary = $derived(running ? (created ? "Pushing…" : "Creating…") : created ? "Retry push" : "Create repository");
  const locked = $derived(running || created !== null);

  let frame = $state<{ keepFocus: () => void }>();
  // What had the focus may be gone (Try again, once the accounts come; the fields read-only while
  // it works): the name takes it back when it can, else the dialog keeps it (Stop, Create).
  $effect(() => {
    void running;
    void created;
    void owners.loading;
    void tick().then(() => {
      const now = document.activeElement;
      const lost = now === null || now === document.body;
      const name = document.getElementById(`${uid}-name`);
      if (lost && !running && created === null && name) name.focus();
      else frame?.keepFocus();
    });
  });

  onMount(() => {
    void loadOwners();
  });

  const stopEvents = onEvent<OpProgress>("op-progress", (p) => {
    if (p.repoId !== repoId || !running) return;
    if (p.line.startsWith(`Creating ${repo} on `)) bind(p.opId);
    if (opId !== null && p.opId !== opId) return;
    if (p.line.endsWith("…") && (p.line.startsWith("Creating ") || p.line.startsWith("Pushing "))) {
      step = p.line;
      progressLine = "";
    } else {
      progressLine = p.line;
    }
  });
  onDestroy(stopEvents);

  function openUrl(url: string) {
    void openExternal(repoId, { target: "url", url });
  }

  /** Says it is done, with the page to open, and closes. */
  function done(title: Notice["title"] | string, note: Notice["note"] | string, url: string, opIdDone: number) {
    close();
    notify({
      kind: "success",
      message: title,
      note,
      actions: [
        { label: "Open on GitHub", run: () => openUrl(url) },
        { label: "Copy link", keepOpen: true, run: () => copyLink(url) },
      ],
      persistent: true,
      until: { repoId, opId: opIdDone },
    });
  }

  function urlOf(outcome: OpOutcome): { label: string; url: string } | null {
    const hint = outcome.hints.find((h) => h.kind === "open_url");
    return hint?.kind === "open_url" ? { label: hint.label, url: hint.url } : null;
  }

  async function focusField(field: InputField) {
    await tick();
    const el = document.getElementById(field === "owner" ? `${uid}-owner` : `${uid}-name`);
    el?.focus();
    if (el instanceof HTMLInputElement) el.select();
  }

  /** Runs `request` with the dialog open, its steps and progress shown, until its outcome. */
  async function run(request: OpRequest, title: string): Promise<OpOutcome | null> {
    expectedTitle = title;
    running = true;
    failure = null;
    fieldProblem = null;
    progressLine = "";
    opId = null;
    stopWanted = false;
    try {
      return await runOp(repoId, request, { ownErrors: ["bad_name", "bad_request"], ownOutcome: true });
    } catch (e) {
      if (e instanceof CoreError && (e.code === "bad_name" || e.code === "bad_request")) {
        const text = [{ text: e.message }];
        if (e.field === "name" || e.field === "owner") {
          fieldProblem = { field: e.field, title: text, note: [] };
          void focusField(e.field);
        } else failure = { title: text, note: [], detail: null, link: null, logFrom: 0 };
      }
      // Anything else was reported by runOp.
      return null;
    } finally {
      running = false;
    }
  }

  async function create() {
    const sent = { host: hostName, owner, name, branch: push ? canPush.branch : null };
    step = `Creating ${sent.owner}/${sent.name} on ${sent.host}…`;
    const outcome = await run({
      op: "repo_create",
      host: sent.host,
      owner: sent.owner,
      name: sent.name,
      private: isPrivate,
      description: description.trim(),
      push: sent.branch,
    }, sent.branch ? `Create ${sent.owner}/${sent.name} on GitHub and push ${sent.branch}` : `Create ${sent.owner}/${sent.name} on GitHub`);
    if (!outcome) return;
    const link = urlOf(outcome);
    const url = link?.url ?? pageOf(sent.host, sent.owner, sent.name);
    if (outcome.status === "done") {
      done(outcome.notice.title, outcome.notice.note, url, outcome.opId);
      return;
    }
    const retry = outcome.hints.find((h) => h.kind === "push");
    if (retry?.kind === "push") created = { repo: `${sent.owner}/${sent.name}`, url, branch: retry.branch };
    if (outcome.field === "name" || outcome.field === "owner") {
      fieldProblem = { field: outcome.field, title: outcome.notice.title, note: outcome.notice.note };
      void focusField(outcome.field);
      return;
    }
    // Stopped before gh was asked anything: said plainly.
    const early = !created && link === null && outcome.notice.note.length === 0 && outcome.message.startsWith("Stopped");
    failure = {
      title: outcome.notice.title,
      note: early ? [{ text: "Nothing was created: gh had not started." }] : outcome.notice.note,
      detail: outcome.detail,
      // Made: the page is in the box at the top.
      link: created ? null : link,
      logFrom: outcome.logFrom,
    };
  }

  async function retryPush() {
    const made = created;
    if (!made) return;
    step = `Pushing ${made.branch} to ${REMOTE}…`;
    const outcome = await run(
      { op: "push", branch: made.branch, remote: REMOTE, to: null, force: false },
      `Push ${made.branch} to ${REMOTE}/${made.branch}`,
    );
    if (!outcome) return;
    if (outcome.status === "done") {
      done(`Created ${made.repo} on GitHub`, outcome.notice.title, made.url, outcome.opId);
      return;
    }
    failure = { title: outcome.notice.title, note: outcome.notice.note, detail: outcome.detail, link: null, logFrom: outcome.logFrom };
  }

  function submit() {
    if (!valid) return;
    void (created ? retryPush() : create());
  }

  function cancel() {
    if (running) {
      if (opId !== null) void api.stopOp(repoId, opId).catch(() => {});
      else stopWanted = true;
      return;
    }
    close();
  }

  /** The name, owner or host was edited: the core's word on the old one no longer applies. */
  function edited() {
    fieldProblem = null;
  }

  const ownersLoading = $derived(owners.hosts === null);
  const ownerProblem = $derived(host && host.problem !== null && !owners.loading ? host : null);
  const nameShown = $derived(nameTouched || name !== "");
</script>

{#snippet spinner()}
  <svg class="spin" width="13" height="13" viewBox="0 0 16 16" aria-hidden="true">
    <circle cx="8" cy="8" r="5.6" fill="none" stroke="currentColor" stroke-opacity="0.25" stroke-width="1.8" />
    <path d="M8 2.4a5.6 5.6 0 0 1 5.6 5.6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
  </svg>
{/snippet}

<Dialog
  bind:this={frame}
  title="Create a repository on GitHub"
  {primary}
  wide
  {valid}
  once={false}
  cancelLabel={running ? "Stop" : created ? "Close" : "Cancel"}
  onSubmit={submit}
  onCancel={cancel}
>
  <div data-testid="repo-create">
    {#if created}
      <div class="made" role="status" data-testid="repo-create-made">
        <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r="6.6" fill="none" stroke="currentColor" stroke-width="1.4" />
          <path d="m5.2 8.2 2 2 3.8-4.2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span><strong>{created.repo}</strong> is on GitHub, as this repository’s <code>{REMOTE}</code>.</span>
        <button type="button" class="link-btn" onclick={() => openUrl(created!.url)}>Open on GitHub</button>
      </div>
    {/if}

    {#if signedIn.length > 1}
      <div class="field first">
        <label class="field-label" for="{uid}-host">Host</label>
        <div class="select-wrap">
          <select id="{uid}-host" class="select" bind:value={hostName} disabled={locked} onchange={edited} data-testid="repo-create-host">
            {#each signedIn as h (h.host)}
              <option value={h.host}>{h.host}</option>
            {/each}
          </select>
        </div>
      </div>
    {/if}

    <div class="where" class:first={signedIn.length <= 1 && !created}>
      <div class="field owner">
        <label class="field-label" for="{uid}-owner">Owner</label>
        <div class="select-wrap">
          <select
            id="{uid}-owner"
            class="select"
            bind:value={owner}
            disabled={locked || ownerList.length === 0}
            aria-invalid={fieldProblem?.field === "owner" ? true : undefined}
            aria-describedby="{uid}-hint"
            onchange={edited}
            data-testid="repo-create-owner"
          >
            {#if ownerList.length === 0}
              <option value="">{ownersLoading || owners.loading ? "Reading your accounts…" : "No account"}</option>
            {/if}
            {#each ownerList as o, i (o)}
              <option value={o}>{o}{i === 0 ? " (you)" : ""}</option>
            {/each}
          </select>
        </div>
      </div>
      <span class="slash" aria-hidden="true">/</span>
      <div class="field grow">
        <label class="field-label" for="{uid}-name">Repository name</label>
        <input
          id="{uid}-name"
          class="text-input mono-input"
          type="text"
          bind:value={name}
          readonly={locked}
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          maxlength="200"
          aria-invalid={(nameShown && nameProblem !== null) || fieldProblem?.field === "name" ? true : undefined}
          aria-describedby="{uid}-hint"
          oninput={() => {
            nameTouched = true;
            edited();
          }}
          data-autofocus
          data-testid="repo-create-name"
        />
      </div>
    </div>
    <p
      class="field-hint"
      class:problem={!!fieldProblem || (nameShown && nameProblem !== null) || !!already}
      id="{uid}-hint"
      aria-live="polite"
      data-testid="repo-create-hint"
    >
      {#if already}
        {already}.
      {:else if fieldProblem}
        <NoticeText line={fieldProblem.title} />{#if fieldProblem.note.length > 0}. <NoticeText line={fieldProblem.note} />{/if}
      {:else if nameProblem !== null}
        {nameProblem}
      {:else if owner !== ""}
        <span class="arrow" aria-hidden="true">→</span>
        <code class="page">{hostName}/{repo}</code><span class="quiet">{` · added here as ${REMOTE}`}</span>
      {:else}
        {" "}
      {/if}
    </p>

    {#if ownerProblem}
      <div class="state" role="alert" data-testid="repo-create-owners-problem" data-state={ownerProblem.problem}>
        <p class="lead">{OWNERS_PROBLEM[ownerProblem.problem!]}</p>
        <p>{ownerProblem.message}</p>
        {#if ownerProblem.detail}
          <details class="detail">
            <summary>What gh said</summary>
            <pre>{ownerProblem.detail}</pre>
          </details>
        {/if}
        <div class="state-actions">
          {#if ownerProblem.problem === "no_gh"}
            <button type="button" class="link-btn" onclick={() => void api.openWeb("link", "https://cli.github.com").catch(() => {})}
              >Get the GitHub CLI</button
            >
          {/if}
          <button type="button" class="link-btn" data-testid="repo-create-owners-retry" onclick={() => void loadOwners()}>Try again</button>
        </div>
      </div>
    {/if}

    <div class="field visibility">
      <span class="field-label" id="{uid}-visibility">Visibility</span>
      <div class="inline">
        <Segmented
          label="Visibility"
          testid="repo-create-visibility"
          value={isPrivate ? "private" : "public"}
          options={[
            { value: "private", label: "Private" },
            { value: "public", label: "Public" },
          ]}
          onchange={(v) => {
            if (!locked) isPrivate = v === "private";
          }}
        />
        <span class="vis-note" data-testid="repo-create-visibility-note">
          {isPrivate ? "Only you and those you give access can see it." : "Anyone on the internet can see it."}
        </span>
      </div>
    </div>

    <div class="field">
      <label class="field-label" for="{uid}-description">Description <span class="optional">(optional)</span></label>
      <input
        id="{uid}-description"
        class="text-input"
        type="text"
        bind:value={description}
        readonly={locked}
        autocomplete="off"
        aria-invalid={descriptionProblem !== null ? true : undefined}
        aria-describedby={descriptionProblem !== null ? `${uid}-description-hint` : undefined}
        data-testid="repo-create-description"
      />
      {#if descriptionProblem !== null}
        <p class="field-hint problem" id="{uid}-description-hint">{descriptionProblem}</p>
      {/if}
    </div>

    <label class="check-row" data-testid="repo-create-push-row">
      <input class="checkbox" type="checkbox" bind:checked={push} disabled={locked || canPush.why !== null} data-testid="repo-create-push" />
      <span>
        {canPush.branch ? `Push ${shown(canPush.branch)}` : "Push the current branch"}
        <span class="check-note">
          {canPush.why ?? (push ? `Its upstream becomes ${shown(`${REMOTE}/${canPush.branch}`)}.` : "Nothing is pushed: push it later.")}
        </span>
      </span>
    </label>

    {#if running}
      <div class="progress" role="status" data-testid="repo-create-progress">
        <div class="phase">
          {@render spinner()}
          <span class="step">{step}</span>
          {#if progress?.percent != null}<span class="pct">{progress.percent}%</span>{/if}
        </div>
        {#if progress}
          <p class="rest">{visibleText(progress.phase)}{progress.rest ? ` ${visibleText(progress.rest)}` : ""}</p>
        {/if}
      </div>
    {:else if failure}
      <div class="failure" role="alert" data-testid="repo-create-failure">
        <p class="headline"><NoticeText line={failure.title} /></p>
        {#if failure.note.length > 0}<p class="note"><NoticeText line={failure.note} /></p>{/if}
        {#if failure.detail}
          <details class="detail">
            <summary>{created ? "git’s output" : "What gh said"}</summary>
            <pre>{failure.detail}</pre>
          </details>
        {/if}
        {#if failure.link || failure.logFrom > 0}
          <div class="state-actions">
            {#if failure.link}
              {@const link = failure.link}
              <button type="button" class="link-btn" onclick={() => openUrl(link.url)}>{link.label}</button>
            {/if}
            {#if failure.logFrom > 0}
              <button type="button" class="link-btn" onclick={() => showLog(repoId, failure!.logFrom)}>Show log</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>
</Dialog>

<style>
  .first {
    margin-top: 2px;
  }

  .made {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
    padding: 8px 11px;
    border: 1px solid color-mix(in srgb, var(--success) 40%, var(--border));
    border-radius: 8px;
    background: var(--bg-selected);
    font-size: var(--fs-sm);
    line-height: 1.4;
  }

  .made svg {
    flex: none;
    color: var(--success);
  }

  .made span {
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .made code,
  .page {
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }

  .where {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .where .field {
    margin-top: 0;
  }

  .where:not(.first) {
    margin-top: 14px;
  }

  .owner {
    flex: 0 1 190px;
    min-width: 0;
  }

  .owner .select {
    text-overflow: ellipsis;
  }

  .grow {
    flex: 1 1 auto;
    min-width: 0;
  }

  .slash {
    flex: none;
    padding-bottom: 6px;
    color: var(--text-faint);
    font-size: 16px;
  }

  .mono-input {
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }

  .field-hint {
    margin-top: 6px;
  }

  .arrow,
  .quiet {
    color: var(--text-faint);
  }

  .visibility .inline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }

  .vis-note {
    color: var(--text-muted);
    font-size: var(--fs-sm);
  }

  .state {
    margin-top: 10px;
    padding: 9px 11px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--bg);
    font-size: var(--fs-sm);
    line-height: 1.45;
  }

  .state .lead {
    color: var(--text);
    font-weight: 600;
  }

  .state p + p {
    margin-top: 2px;
    color: var(--text-muted);
  }

  .state-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    margin-top: 6px;
  }

  .progress {
    margin-top: 12px;
    font-size: var(--fs-sm);
  }

  .phase {
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 550;
  }

  .step {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pct {
    flex: none;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .spin {
    flex: none;
    color: var(--accent);
    animation: spin 0.8s linear infinite;
  }

  .rest {
    min-height: 16px;
    margin-top: 4px;
    padding-left: 20px;
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    white-space: pre;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .failure {
    margin-top: 12px;
    padding: 9px 11px;
    border: 1px solid color-mix(in srgb, var(--danger) 35%, var(--border));
    border-radius: 8px;
    background: var(--danger-tint);
    font-size: var(--fs-sm);
    line-height: 1.45;
  }

  .failure .headline {
    color: var(--danger);
    font-weight: 600;
  }

  .failure .note {
    margin-top: 2px;
    color: var(--text);
  }

  .link-btn {
    flex: none;
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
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

  .detail {
    margin-top: 6px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }

  .detail pre {
    max-height: 120px;
    margin: 6px 0 0;
    overflow: auto;
    font-family: var(--font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
