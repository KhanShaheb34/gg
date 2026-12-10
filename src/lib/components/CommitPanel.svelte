<!--
  The commit panel, the side panel's Commit tab: the changed files of one worktree (the
  active one, unless another was asked for), each with a box, all ticked to begin with, and a
  message; Commit, and Commit & Push naming where the push goes. Commits run in the active
  worktree: shown another, a line at the top names it, with a button back to the active
  worktree's panel, and the panel lists its files and offers to make it active, one click.

  The list (sorted by path, as the core gives it) draws only the rows in view, so 5,000 files
  cost what thirty do. Each row: its box, its status letter in the app's file colours, its
  path cut in the middle so the file name stays (a rename "old → new"). A conflicted file, or
  one whose name git cannot take (not UTF-8), cannot be ticked: it says why, under it. A click
  on a row's box ticks it; anywhere else on the row shows the file's changes where the graph
  is (DiffView), its row marked as the current one. The list takes the keys: arrows move (the
  changes shown follow them), Enter shows a file's changes, Space ticks, Cmd+A ticks every
  file. While a merge is
  concluded, every tracked file is ticked and stays so; new files are up to the user. A
  conflicted file says how far it is as the conflict banner does: still with conflict markers,
  or resolved and ready to stage (Continue, in the banner, stages it). A list that cannot be
  read says so once, in its place, with Retry; one read before stays shown.

  Under the message, "Committed on branch" (CommittedFiles) lists what the branch's commits
  change from where it left its base, read-only.

  The list follows the worktree as it changes, keeping ticks and the message; the message is
  kept per worktree while the app runs, closed or not. Cmd+Enter in the message commits;
  Escape there leaves the message for the list (the tab stays). git's message for a merge
  stopped here goes into an empty field, and replaces itself while untouched (a later merge's,
  or nothing once the merge is over). With no file ticked (and no merge to conclude, no
  conflict), "Commit with no changes" under the buttons makes both buttons make an empty
  commit (git commit --allow-empty): the usual way to run a branch's CI again. It is off until
  asked for, so an unticked list never commits by mistake. "Amend last commit", beside it,
  makes the commit take the place of the last one: the field takes that commit's message (what
  was typed comes back when it is unticked), the button says Amend, the ticked files join that
  commit's changes, and with none ticked only its message changes; it is not pushed from here.
  A file's menu also stashes or discards its changes (every ticked file's, when it is one of
  several ticked); the core asks before it discards. What stops a commit is said under
  the buttons. A commit made clears the message and the ticks (the notice offers the push when
  it was not pushed); with nothing left, the tab stays, saying all changes are committed, with
  the branch's committed files open under it. A failure (a hook's output) is a notice with
  Show log, and the message stays.

  At the least window size the buttons stay in the panel: the message and what is said under
  it (an AI tool's failure) scroll in their own region when the panel is short.
-->
<script lang="ts" module>
  /** Worktrees whose message came back from before gg was last closed (until it is emptied). */
  const restoredFrom = new Set<string>();
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { shortenPath, shortHash, visibleText } from "../format";
  import { api } from "../ipc";
  import { makeActiveReason } from "../menus/worktreeMenu";
  import { isMac } from "../platform";
  import { app } from "../state/app.svelte";
  import { runOp } from "../state/ops.svelte";
  import { showDialog } from "../state/overlays.svelte";
  import type { RepoView } from "../state/repo.svelte";
  import { closeCommit, commitDrafts, makeActive, openCommit, panelState } from "../state/worktrees.svelte";
  import { openFileMenu } from "../state/fileMenu";
  import { currentIn, diffOf, followList, hoverDiffFile, openDiff, type DiffFile, type DiffOrigin } from "../state/diff.svelte";
  import { draftKey, keepDraft, kept, keptDraft } from "../state/drafts.svelte";
  import { cancelGeneration, commitJob, generate, newRequestId } from "../state/ai.svelte";
  import type { FileEntry, HeadInfo, OpRequest } from "../types";
  import AiGenerate from "./AiGenerate.svelte";
  import AiProblem from "./AiProblem.svelte";
  import CommittedFiles from "./CommittedFiles.svelte";
  import StashSaveDialog from "./dialogs/StashSaveDialog.svelte";
  import MiddleText from "./MiddleText.svelte";

  let { view, path }: { view: RepoView; path: string } = $props();

  /** Height of a row, and of one that says why it cannot be ticked, px. */
  const ROW_H = 26;
  const NOTED_H = 42;
  /** Rows drawn beyond each edge of the view. */
  const OVERSCAN = 8;
  /** The soft limit of a commit's first line. */
  const SUBJECT_MAX = 72;
  const COMMIT_KEYS = isMac() ? "⌘↩" : "Ctrl+Enter";

  const panel = $derived(panelState(view.repoId));
  const snap = $derived(view.snapshot);
  const wt = $derived(snap.worktrees.find((w) => w.path === path) ?? null);
  const active = $derived(wt?.active ?? snap.activeWorktree === path);
  /** Stopped there (the active worktree's state). */
  const stopped = $derived(active ? snap.inProgress : null);
  const merging = $derived(stopped?.kind === "merge");

  let files = $state.raw<FileEntry[] | null>(null);
  /** HEAD as the snapshot showed it when the list was asked for: what the ticks belong to. */
  let filesHead = $state.raw<HeadInfo | null>(null);
  let truncated = $state(false);
  /** The remote the core pushes this branch to (git's rule, as pull requests do); null until read. */
  let pushRemote = $state<string | null>(null);
  let readError: string | null = $state(null);
  /** The paths ticked. */
  let ticked = $state.raw<Set<string>>(new Set());
  /** Everything was ticked and nothing unticked since: files that appear come ticked too. */
  let tickNew = true;
  let message = $state(untrack(() => commitDrafts.get(path) ?? ""));
  let pending: "commit" | "push" | null = $state(null);
  /** The user asked for a commit with no changes ("Commit with no changes"). */
  let allowEmpty = $state(false);
  /** The user asked for the commit to take the place of the last one ("Amend last commit"). */
  let amend = $state(false);
  /** The last commit's message as put in the field when Amend was ticked (null: none was). */
  let amendMessage: string | null = null;
  /** The last commit's message is being read for the tick: no amend until it is in the field. */
  let amendReading = $state(false);
  /** What the field held before that. */
  let beforeAmend = "";
  let switching = $state(false);

  // ---- The diff view: a file's changes, shown where the graph is ----

  /** The tab's diff view, and this list as it knows it. */
  const diff = $derived(diffOf(view.repoId));
  const origin: DiffOrigin = $derived({ kind: "worktree", worktree: path });
  /** The file whose changes show, when they were opened from this list. */
  const current = $derived(currentIn(diff, origin));
  const asDiffFile = (f: FileEntry): DiffFile => ({ path: f.path, oldPath: f.origPath, status: f.status });

  /** Shows the changes of file `i` (its row the current one). */
  function showChanges(i: number) {
    if (!files?.[i]) return;
    cursor = i;
    openDiff(diff, origin, files.map(asDiffFile), asDiffFile(files[i]));
  }

  /** Shows the changes of the file at `filePath` as the list has it now (none if it is gone). */
  function showChangesOf(filePath: string) {
    showChanges(files?.findIndex((f) => f.path === filePath) ?? -1);
  }

  /** How far each conflicted file is resolved, as the conflict banner says it (what git is stopped in). */
  const conflictStates = $derived(new Map((stopped?.files ?? []).map((c) => [c.path, c.state])));

  /** Why a file cannot be ticked, or null. */
  function blocked(f: FileEntry): string | null {
    if (f.status === "U") {
      if (stopped === null) return "Resolve it in your editor, then stage it (git add).";
      switch (conflictStates.get(f.path)) {
        case "resolved":
          return "Resolved, ready to stage: Continue, in the banner, stages it.";
        case "undecided":
          return "Check it in your editor: Continue, in the banner, stages it.";
        default:
          return "Has conflict markers: resolve it in your editor.";
      }
    }
    if (!f.committable) return f.reason ?? "git cannot take this name.";
    return null;
  }
  /** A sentence of its own said after a colon: its first letter lower-cased. */
  const midSentence = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);
  /** Ticked and kept so: a tracked file while a merge is concluded. */
  const locked = (f: FileEntry) => merging && f.status !== "?" && blocked(f) === null;
  const isTicked = (f: FileEntry) => blocked(f) === null && (locked(f) || ticked.has(f.path));

  const tickable = $derived((files ?? []).filter((f) => blocked(f) === null));
  const chosen = $derived((files ?? []).filter(isTicked));
  const conflicted = $derived((files ?? []).filter((f) => f.status === "U"));
  const conflicts = $derived(conflicted.length);
  /** Conflicted files the banner calls resolved (no markers left): ready to stage. */
  const readyToStage = $derived(conflicted.filter((f) => conflictStates.get(f.path) === "resolved").length);
  /** "Commit with no changes" is offered: nothing ticked, nothing stopped here, no conflict. */
  const emptyOffered = $derived(
    active && files !== null && stopped === null && conflicts === 0 && chosen.length === 0 && !amend,
  );
  /** The commit asked for is an empty one. */
  const emptyCommit = $derived(emptyOffered && allowEmpty);
  /** "Amend last commit" is offered: there is a commit, nothing stopped here, no conflict. */
  const amendOffered = $derived(active && files !== null && stopped === null && conflicts === 0 && snap.head.hash !== null);
  /** The commit asked for takes the place of the last one. */
  const amending = $derived(amendOffered && amend);
  /** Tracked files a merge needs that cannot go in yet for a reason other than a conflict (said up front). */
  const mergeBlocked = $derived(
    merging ? (files ?? []).filter((f) => f.status !== "?" && f.status !== "U" && blocked(f) !== null) : [],
  );
  /** The conflicts of the merge, in one line: how many are resolved, ready to stage. */
  const mergeConflictLine = $derived.by(() => {
    if (!merging || conflicts === 0) return null;
    const n = (k: number) => `${k} conflicted file${k === 1 ? "" : "s"}`;
    if (readyToStage === conflicts)
      return `${conflicts === 1 ? "The conflicted file is" : `All ${conflicts} conflicted files are`} resolved, ready to stage: Continue, in the banner, stages ${conflicts === 1 ? "it" : "them"}.`;
    if (readyToStage === 0) return `${n(conflicts)} still ${conflicts === 1 ? "has" : "have"} conflict markers: resolve ${conflicts === 1 ? "it" : "them"} in your editor.`;
    return `${readyToStage} of ${n(conflicts)} resolved, ready to stage; the rest still have conflict markers.`;
  });

  /**
   * The worktree has uncommitted changes: the files listed (until they are read, its status's
   * counts). "Committed on branch" starts closed then.
   */
  const dirty = $derived.by(() => {
    if (files !== null) return files.length > 0;
    const status = active ? snap.status : wt?.status;
    return status ? status.changed + status.untracked > 0 : false;
  });

  // ---- Reading the files ----

  let asked = 0;
  /** A commit was made here: with nothing left, the list says all changes are committed. */
  let committedHere = $state(false);
  /** git's message for the merge stopped here, as last offered (null: none). */
  let offeredMergeMessage: string | null = null;
  /** A read is under way (Retry waits for it). */
  let reading = $state(false);
  async function load() {
    const n = ++asked;
    // The list read is of the repository as this snapshot shows it: a commit of these
    // ticks expects that HEAD, not one that came later; and only one read while this worktree
    // was the active one (the snapshot's HEAD is the active worktree's).
    const head = untrack(() => (active ? snap.head : null));
    reading = true;
    try {
      const got = await api.worktreeFiles(view.repoId, path);
      if (n !== asked) return;
      const before = files;
      const cursorPath = before?.[cursor]?.path;
      files = got.files;
      filesHead = head;
      truncated = got.truncated;
      pushRemote = got.pushRemote;
      readError = null;
      // Ticks follow the list: gone files go; new ones come ticked while everything is.
      const known = new Set((before ?? []).map((f) => f.path));
      const next = new Set<string>();
      for (const f of got.files) {
        if (blocked(f) !== null) continue;
        if (ticked.has(f.path) || (tickNew && (before === null || !known.has(f.path)))) next.add(f.path);
      }
      ticked = next;
      // The changes shown follow the list: a file gone from it (committed, put back) gives way
      // to the one in its place.
      untrack(() => followList(diff, origin, got.files.map(asDiffFile)));
      // The keys stay on the same file: the one shown from this list, else the one they were on.
      const keep = untrack(() => currentIn(diff, origin)) ?? cursorPath;
      const at = keep === undefined ? -1 : got.files.findIndex((f) => f.path === keep);
      if (at >= 0) cursor = at;
      // Concluding a merge: an empty field gets git's own message for it. One it offered and
      // the user left as it was is replaced by the next merge's, or taken out once no merge
      // is stopped here (an aborted one's never stays for the next).
      const offered = untrack(() => active) ? got.mergeMessage : null;
      if (offered !== offeredMergeMessage) {
        const current = untrack(() => message);
        const untouched = current.trim() === "" || (offeredMergeMessage !== null && current === offeredMergeMessage);
        if (untouched) message = offered ?? "";
        offeredMergeMessage = offered;
      }
      if (got.files.length > 0) committedHere = false;
    } catch (e) {
      if (n !== asked) return;
      readError = e instanceof Error ? e.message : String(e);
    } finally {
      if (n === asked) reading = false;
    }
  }

  /** Retry, after a read that failed: a read now (one under way is overtaken: the newest answer wins). */
  function retry() {
    void load();
  }

  // Read again whenever the repository's state moves (a file written, a commit made), at most
  // every 150 ms. Only those are followed: the read's own result must not ask for another.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void snap.seq;
    void wt?.status;
    void path;
    const first = untrack(() => files === null);
    clearTimeout(timer);
    timer = setTimeout(() => void load(), first ? 0 : 150);
    return () => clearTimeout(timer);
  });

  // The message is kept for the worktree while the app runs, and across a quit (gg's config
  // folder; not git's merge message left as offered). One kept from before fills an empty
  // field once read, and says so, with Discard.
  $effect(() => {
    // Under the amend's message, the draft is what was typed before the tick (as kept below):
    // the panel opened again starts unticked, with that.
    const draft = message === amendMessage ? beforeAmend : message;
    if (draft === "") commitDrafts.delete(path);
    else commitDrafts.set(path, draft);
  });
  let restored = $state(untrack(() => restoredFrom.has(path)));
  $effect(() => {
    if (!kept.loaded) return;
    untrack(() => {
      if (message !== "") return;
      const was = keptDraft(draftKey.commit(path));
      if (was === undefined) return;
      message = was;
      restored = true;
      restoredFrom.add(path);
    });
  });
  $effect(() => {
    if (!kept.loaded) return;
    const text = message;
    // git's merge message as offered, and the last commit's as offered for an amend, are not
    // the user's drafts: under the amend's, what was typed before the tick still is.
    const draft = text === amendMessage ? beforeAmend : text;
    keepDraft(draftKey.commit(path), draft === offeredMergeMessage ? "" : draft);
    if (text === "") {
      restored = false;
      restoredFrom.delete(path);
    }
  });

  // ---- Ticking ----

  function toggle(f: FileEntry) {
    if (blocked(f) !== null || locked(f) || pending) return;
    const next = new Set(ticked);
    if (!next.delete(f.path)) next.add(f.path);
    else tickNew = false;
    ticked = next;
  }

  const allState = $derived(
    tickable.length === 0 || chosen.length === 0 ? "false" : chosen.length === tickable.length ? "true" : "mixed",
  );

  function tickAll(on: boolean) {
    if (pending) return;
    ticked = on ? new Set(tickable.map((f) => f.path)) : new Set();
    tickNew = on;
  }

  // ---- The list: rows in view, keys ----

  let scroller: HTMLDivElement | undefined = $state();
  let top = $state(0);
  let height = $state(0);
  /** The row the keys are on. */
  let cursor = $state(0);
  // While this list's file is shown, the keys are on it, however it came to be shown (the
  // view's previous and next, a menu, the list read again).
  $effect(() => {
    const at = current === null ? -1 : (files?.findIndex((f) => f.path === current) ?? -1);
    if (at >= 0) cursor = at;
  });
  const uid = Math.random().toString(36).slice(2, 8);

  /** Each row's top, and the list's height. */
  const layout = $derived.by(() => {
    const tops: number[] = [];
    let y = 0;
    for (const f of files ?? []) {
      tops.push(y);
      y += blocked(f) === null ? ROW_H : NOTED_H;
    }
    return { tops, total: y };
  });

  /** The first row whose bottom is below `y`. */
  function rowAtY(y: number): number {
    const { tops } = layout;
    let lo = 0;
    let hi = tops.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (tops[mid] <= y) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  const first = $derived(Math.max(0, rowAtY(top) - OVERSCAN));
  const last = $derived(Math.min(files?.length ?? 0, rowAtY(top + height) + 1 + OVERSCAN));
  const shown = $derived((files ?? []).slice(first, last));
  /** The row the keys are on, when it is drawn (the active descendant is never a row that is not). */
  const activeRow = $derived.by(() => {
    if (!files || files.length === 0) return null;
    const i = Math.min(cursor, files.length - 1);
    return i >= first && i < last ? i : null;
  });

  function moveTo(i: number) {
    if (!files || files.length === 0 || !scroller) return;
    cursor = Math.max(0, Math.min(files.length - 1, i));
    const y = layout.tops[cursor];
    const h = blocked(files[cursor]) === null ? ROW_H : NOTED_H;
    if (y < scroller.scrollTop) scroller.scrollTop = y;
    else if (y + h > scroller.scrollTop + scroller.clientHeight) scroller.scrollTop = y + h - scroller.clientHeight;
    top = scroller.scrollTop;
  }

  /** A file row's menu: Show changes, Copy path, Open in editor, Reveal (a file of the active worktree that is there). */
  function fileMenuAt(f: FileEntry, row: Element | null, at: { x: number; y: number }, keyboard: boolean) {
    const notHere = !active
      ? "Make this worktree active to open its files"
      : f.status === "D"
        ? "Deleted: it is not in the worktree"
        : undefined;
    // Stash and Discard act on the row's file, or on every ticked file when it is one of
    // several: as they are when the menu opens.
    const paths = isTicked(f) && chosen.length > 1 ? chosen.map((c) => c.path) : [f.path];
    const conflictedOnes = paths.length === 1 ? f.status === "U" : false;
    const disabledReason = !active
      ? "Make this worktree active first"
      : snap.head.hash === null
        ? "There is no commit to go back to yet"
        : stopped
          ? `A ${KIND[stopped.kind]} is in progress: continue it or abort it first`
          : conflictedOnes
            ? "Resolve its conflicts first"
            : pending
              ? "A commit is under way"
              : undefined;
    const repoId = view.repoId;
    // A rename not committed yet: HEAD has the file under its old name, whose History it is.
    const headPath = f.status === "R" && f.origPath !== null ? f.origPath : undefined;
    // Found again by its path when chosen: the list may have been read again meanwhile.
    openFileMenu(repoId, { path: f.path, notHere, headPath }, at, row, keyboard, () => showChangesOf(f.path), {
      count: paths.length,
      disabledReason,
      stash: () => showDialog(StashSaveDialog, { repoId, untracked: 0, worktree: path, paths }),
      // The core asks to confirm, saying what happens to the files: no dialog of its own.
      discard: () => void runOp(repoId, { op: "discard", paths, expectWorktree: path }).catch(() => {}),
    }, { kind: "worktree", worktree: path });
  }

  function onListContextMenu(e: MouseEvent) {
    const row = (e.target as Element).closest<HTMLElement>("[data-path]");
    const f = row && files?.find((x) => x.path === row.dataset.path);
    if (!row || !f) return;
    e.preventDefault();
    fileMenuAt(f, row, { x: e.clientX, y: e.clientY }, false);
  }

  function onListKeydown(e: KeyboardEvent) {
    if (!files || files.length === 0) return;
    if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      e.preventDefault();
      const i = Math.min(cursor, files.length - 1);
      const row = scroller?.querySelector(`#cf-${uid}-${i}`) ?? null;
      const r = (row ?? scroller)!.getBoundingClientRect();
      fileMenuAt(files[i], row, { x: r.left + 24, y: r.bottom }, true);
      return;
    }
    const page = Math.max(1, Math.floor((scroller?.clientHeight ?? 0) / ROW_H) - 1);
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "a" && !e.altKey && !e.shiftKey) {
      e.preventDefault();
      tickAll(true);
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    // While its changes show, they follow the row the keys move to.
    const following = current !== null;
    switch (e.key) {
      case "ArrowDown":
        moveTo(cursor + 1);
        break;
      case "ArrowUp":
        moveTo(cursor - 1);
        break;
      case "PageDown":
        moveTo(cursor + page);
        break;
      case "PageUp":
        moveTo(cursor - page);
        break;
      case "Home":
        moveTo(0);
        break;
      case "End":
        moveTo(files.length - 1);
        break;
      case " ":
        toggle(files[Math.min(cursor, files.length - 1)]);
        e.preventDefault();
        return;
      case "Enter":
        if (e.isComposing) return;
        showChanges(Math.min(cursor, files.length - 1));
        e.preventDefault();
        return;
      default:
        return;
    }
    e.preventDefault();
    if (following) showChanges(Math.min(cursor, files.length - 1));
  }

  /** A click on a row: its box ticks it, anywhere else shows its changes (not a click that selected text). */
  function onRowClick(i: number, e: MouseEvent) {
    cursor = i;
    if (!files) return;
    if ((e.target as Element).closest(".hit")) {
      toggle(files[i]);
      return;
    }
    if (!(window.getSelection()?.isCollapsed ?? true)) return;
    showChanges(i);
  }

  // ---- Committing ----

  /**
   * Where Commit & Push sends the branch (its namesake), or why it cannot say: the remote
   * the core named with the file list (git's push rule, the one Create pull request uses too).
   */
  const pushTo = $derived.by((): { remote: string; branch: string } | { why: string } | null => {
    const branch = snap.head.branch;
    if (!active || branch === null || snap.remotes.length === 0 || files === null) return null;
    if (pushRemote === null) return { why: `It is not clear which remote to push ${branch} to: commit, then push from the branch's menu.` };
    return { remote: pushRemote, branch };
  });

  const subject = $derived(message.split("\n", 1)[0]);
  const KIND = { merge: "merge", rebase: "rebase", "cherry-pick": "cherry-pick", revert: "revert" } as const;

  /**
   * Why Commit cannot be pressed now, or null. `said`: whether to say it under the buttons; a
   * failed read is said in the list's place, and a clean list there too, so not twice.
   */
  const blocker = $derived.by((): { why: string; said: boolean } | null => {
    if (!active) return { why: "Make this worktree active to commit.", said: true };
    if (readError !== null) return { why: readError, said: false };
    if (files === null || filesHead === null) return { why: "Reading the changed files…", said: false };
    if (stopped && !merging)
      return { why: `A ${KIND[stopped.kind]} is stopped here: Continue, in the banner, commits its changes (or abort it).`, said: true };
    if (merging && conflicts > 0)
      return {
        why:
          readyToStage === conflicts
            ? "Continue, in the banner, stages the resolved files and concludes the merge."
            : "Resolve the conflicts in your editor, then Continue in the banner.",
        said: true,
      };
    if (merging && truncated) return { why: "More than 5,000 files changed: conclude this merge in a terminal.", said: true };
    if (!emptyCommit && !amending) {
      if (files.length === 0) return { why: "Nothing to commit.", said: false };
      if (chosen.length === 0 && conflicts > 0 && tickable.length === 0)
        return { why: "Conflicted files cannot be committed: resolve them in your editor, then stage them (git add).", said: true };
      if (chosen.length === 0) return { why: "Tick the files to commit.", said: true };
    }
    if (amending && amendReading) return { why: "Reading the last commit's message…", said: false };
    if (message.trim() === "") return { why: writing !== null ? "Writing the message…" : "Write a commit message.", said: true };
    return null;
  });
  const reason = $derived(blocker?.why ?? null);
  const pushReason = $derived(pushTo !== null && "why" in pushTo ? pushTo.why : null);
  /** What is said under the buttons. */
  const saidReason = $derived(blocker !== null ? (blocker.said ? blocker.why : null) : pushReason);

  let field: HTMLTextAreaElement | undefined = $state();

  async function commit(push: boolean) {
    // Only the worktree shown commits, and only while it is the active one: the core refuses
    // a request whose worktree is not active by its turn.
    if (!active || filesHead === null) return;
    if (reason !== null || pending || writing !== null || (push && (amending || pushTo === null || "why" in pushTo))) return;
    const request: OpRequest = {
      op: "commit",
      paths: emptyCommit ? [] : chosen.map((f) => f.path),
      message,
      push,
      empty: emptyCommit,
      amend: amending,
      expectHead: filesHead,
      expectWorktree: path,
    };
    pending = push ? "push" : "commit";
    try {
      const outcome = await runOp(view.repoId, request);
      // Made, whatever followed (a push that failed, a Stop after it): the form starts afresh.
      // (The outcome's snapshot may still show HEAD as it was until the graph has reloaded.)
      if (outcome.committed !== null) {
        // HEAD has moved: no commit until the files are read on the new one (one sent
        // before would name the old HEAD, and be refused).
        filesHead = null;
        message = "";
        allowEmpty = false;
        amend = false;
        amendMessage = null;
        ticked = new Set();
        tickNew = false;
        committedHere = true;
        void load();
      }
    } catch {
      // Reported by runOp; the message stays.
    } finally {
      pending = null;
    }
  }

  // ---- Amend ----

  let amendAsked = 0;
  /**
   * Ticks or unticks "Amend last commit". Ticked: the field takes the last commit's message,
   * and what it held is kept. Unticked: that comes back, unless the message was edited since
   * (it is the user's text now, and stays).
   */
  async function setAmend(on: boolean) {
    amend = on;
    const n = ++amendAsked;
    if (!on) {
      amendReading = false;
      if (amendMessage !== null && message === amendMessage) message = beforeAmend;
      amendMessage = null;
      return;
    }
    const hash = snap.head.hash;
    if (hash === null) return;
    beforeAmend = message;
    amendReading = true;
    try {
      const last = (await api.commitDetails(view.repoId, hash)).message.trimEnd();
      // Still ticked, and the field as it was when it was: the answer is for this tick.
      if (n !== amendAsked || !amend || message !== beforeAmend) return;
      amendMessage = last;
      message = last;
    } catch {
      // The message stays as typed: the amend then carries it.
    } finally {
      if (n === amendAsked) amendReading = false;
    }
  }
  // The last commit is another one, or the same one on another branch (a commit, a checkout):
  // an amend asked for before is not carried over to it. While a commit is on its way the
  // tick stays as sent; it is looked at again once that has ended (made: unticked there;
  // refused because the branch moved: unticked here).
  const amendAt = () => `${snap.head.branch ?? ""}\n${snap.head.hash ?? ""}`;
  let amendHead = untrack(amendAt);
  $effect(() => {
    const at = amendAt();
    if (at === amendHead || pending !== null) return;
    amendHead = at;
    untrack(() => {
      if (amend) void setAmend(false);
    });
  });

  // Amend no longer offered (a conflict came, a stash applied elsewhere): the tick goes, and
  // the message typed before it comes back, so a commit never takes the last one's message
  // without amending it.
  $effect(() => {
    if (!amend || amendOffered || files === null || pending !== null) return;
    untrack(() => void setAmend(false));
  });

  // ---- Generate with AI ----

  /** The worktree's generation, kept outside the panel (see `CommitJob`). */
  const job = $derived(commitJob(path));
  /** The generation under way (its request), or null. */
  const writing = $derived(job.request);
  const aiFailure = $derived(job.failure);
  /** The message the last generation replaced, while the field still holds what it wrote. */
  const undo = $derived(job.undo);
  let aiControl: AiGenerate | undefined = $state();

  /** Why there is nothing to write a message from now, or null. */
  const aiBlocked = $derived.by((): string | null => {
    if (readError !== null) return readError;
    if (files === null) return "Reading the changed files…";
    if (files.length === 0) return "Nothing to describe: no file has changed.";
    if (chosen.length === 0) return "Tick the files to describe.";
    if (pending !== null) return "Committing…";
    return null;
  });

  async function writeMessage() {
    if (writing !== null || aiBlocked !== null) return;
    const id = newRequestId();
    // The worktree's, not this panel's: shown again meanwhile, the panel there sees it, and
    // the answer lands once.
    const j = job;
    const folder = path;
    j.request = id;
    j.failure = null;
    const before = message;
    const outcome = await generate(view.repoId, id, { kind: "commit", path: folder, paths: chosen.map((f) => f.path) });
    // Cancelled, or another took its place: nothing of it lands.
    if (j.request !== id) return;
    j.request = null;
    if (outcome.status === "done" && outcome.message !== null) {
      j.undo = before.trim() !== "" && before !== outcome.message ? { previous: before, generated: outcome.message } : null;
      // Kept for the worktree at once, and put in the field by the panel showing it.
      commitDrafts.set(folder, outcome.message);
      j.delivered = outcome.message;
    } else if (outcome.status === "failed" && outcome.kind !== "cancelled") {
      j.failure = outcome;
    }
  }

  // An answer for this worktree: in the field, the subject in sight, the caret before it.
  $effect(() => {
    const got = job.delivered;
    if (got === null) return;
    untrack(() => {
      message = got;
      job.delivered = null;
      void tick().then(() => {
        field?.focus();
        field?.setSelectionRange(0, 0);
        if (field) field.scrollTop = 0;
      });
    });
  });

  function stopWriting() {
    const id = job.request;
    if (id === null) return;
    // Back to the field as it was at once; the tool is ended.
    job.request = null;
    void cancelGeneration(id);
  }

  function undoGenerated() {
    if (undo === null) return;
    message = undo.previous;
    job.undo = null;
    field?.focus();
  }

  // Edited since: the generated text is the user's now, and there is no undo.
  $effect(() => {
    if (undo !== null && message !== undo.generated) job.undo = null;
  });

  function onMessageKeydown(e: KeyboardEvent) {
    const mod = isMac() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
    if (e.key === "Enter" && mod && !e.isComposing) {
      e.preventDefault();
      void commit(false);
    } else if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "g" && !e.isComposing) {
      e.preventDefault();
      void aiControl?.activate();
    } else if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "z" && undo !== null && message === undo.generated) {
      e.preventDefault();
      undoGenerated();
    } else if (e.key === "Escape" && writing !== null) {
      e.preventDefault();
      stopWriting();
    } else if (e.key === "Escape" && !e.isComposing && pending === null) {
      // Out of the message, into the list; the Commit tab stays (a second Escape, there, goes
      // to the worktree list).
      e.preventDefault();
      (scroller ?? field)?.focus();
    }
  }

  async function activate() {
    switching = true;
    try {
      await makeActive(view.repoId, path, view);
    } finally {
      switching = false;
    }
  }

  // Asked to (Cmd+K, opening): the focus goes to the message, once per request. Shown again
  // (back to its tab) it leaves the focus where it is.
  $effect(() => {
    const request = panel.commitFocus;
    if (request === panel.commitFocusDone) return;
    panel.commitFocusDone = request;
    void tick().then(() => field?.focus());
  });

  // ---- How a row reads ----

  const STATUS_NAMES: Record<FileEntry["status"], string> = {
    M: "Modified",
    A: "Added",
    D: "Deleted",
    R: "Renamed",
    C: "Copied",
    T: "Type changed",
    U: "Conflicted",
    "?": "New, untracked",
  };

  function rowTitle(f: FileEntry): string {
    const p = f.origPath === null ? f.path : `${f.origPath} → ${f.path}`;
    return `${STATUS_NAMES[f.status]}: ${p}${blocked(f) ? `\n${blocked(f)}` : ""}${locked(f) ? "\nPart of the merge: it goes in with it." : ""}`;
  }

  /** The row's accessible name: what changed, and why it cannot be ticked or unticked. */
  function rowLabel(f: FileEntry): string {
    const p = visibleText(f.origPath === null ? f.path : `${f.origPath} to ${f.path}`);
    const why = blocked(f);
    const note = why !== null ? `, ${why}` : locked(f) ? ", goes in with the merge" : "";
    return `${STATUS_NAMES[f.status].toLowerCase()}, ${p}${note}`;
  }

  /** "src/a.ts" → keep the file name: the characters after the last "/". */
  const keepOf = (p: string) => Math.min(48, p.length - p.lastIndexOf("/"));

  const countLine = $derived.by(() => {
    if (files === null) return "";
    const n = files.length;
    const all = `${n}${truncated ? "+" : ""} file${n === 1 ? "" : "s"}`;
    return `${chosen.length} of ${all} ticked`;
  });
</script>

<!-- Escape goes back to the worktree list (before it would hide a panel lying over the graph). -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="commit"
  data-testid="commit-panel"
  onkeydown={(e) => {
    if (e.key !== "Escape" || e.isComposing) return;
    if (!e.defaultPrevented && writing !== null) {
      e.preventDefault();
      stopWriting();
    } else if (!e.defaultPrevented && pending === null) {
      e.preventDefault();
      closeCommit(view);
    }
  }}
>
  {#if !active}
    <!-- Which worktree this is (the active one is named at the top of the window), and the
         way back to the active one's commit panel. -->
    <div class="for" data-testid="commit-worktree">
      <svg class="folder" width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
        <path
          d="M1.8 3.6c0-.6.5-1.1 1.1-1.1h2.8l1.2 1.3h4.2c.6 0 1.1.5 1.1 1.1v5.3c0 .6-.5 1.1-1.1 1.1H2.9c-.6 0-1.1-.5-1.1-1.1z"
          fill="none"
          stroke="currentColor"
          stroke-width="1.15"
          stroke-linejoin="round"
        />
      </svg>
      <MiddleText
        class="for-name"
        text={wt?.branch ?? (wt?.head ? `${shortHash(wt.head)} (detached)` : shortenPath(path, app.homeDir))}
        keep={12}
        title={shortenPath(path, app.homeDir)}
      />
      <button
        class="icon-btn small"
        aria-label="Back to the active worktree's commit panel"
        title="Back to the active worktree's commit panel{snap.head.branch ? ` (${snap.head.branch})` : ''}"
        data-testid="commit-worktree-return"
        onclick={() => openCommit(view)}
      >
        <!-- An arrow turning back. -->
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
          <path
            d="M5.2 3.4 2.6 6l2.6 2.6M2.9 6h5.4a2.9 2.9 0 0 1 0 5.8H6.6"
            fill="none"
            stroke="currentColor"
            stroke-width="1.35"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
    </div>
    <!-- Why it cannot be made active now, as the worktree row says. -->
    {@const why = wt ? makeActiveReason(wt, snap) : undefined}
    <div class="elsewhere" data-testid="commit-elsewhere">
      <p>Commits run in the active worktree. Make this one active to commit its changes.</p>
      <button class="button primary small" disabled={switching || why !== undefined} onclick={() => void activate()}
        >{switching ? "Switching…" : "Make it active"}</button
      >
      {#if why !== undefined && !switching}
        <p class="why" data-testid="commit-elsewhere-why">{why}.</p>
      {/if}
    </div>
  {:else if merging}
    <p class="banner" data-testid="commit-merge">
      Concluding the merge{stopped?.incoming ? ` of ${visibleText(stopped.incoming)}` : ""}: every changed tracked file goes into it.
      {#if mergeConflictLine !== null}
        <span class="blocked" data-testid="commit-merge-conflicts">{mergeConflictLine}</span>
      {/if}
      {#each mergeBlocked.slice(0, 3) as f (f.path)}
        <span class="blocked">{visibleText(f.path)} cannot go in yet: {midSentence(blocked(f) ?? "")}</span>
      {/each}
      {#if mergeBlocked.length > 3}
        <span class="blocked">And {mergeBlocked.length - 3} more.</span>
      {/if}
    </p>
  {/if}

  <div class="all">
    <input
      class="checkbox"
      type="checkbox"
      aria-label="Tick every file"
      data-checked={allState === "true"}
      checked={allState === "true"}
      indeterminate={allState === "mixed"}
      disabled={tickable.length === 0 || pending !== null || (merging && tickable.every(locked))}
      onchange={() => tickAll(allState !== "true")}
      data-testid="tick-all"
    />
    <span class="count" data-testid="commit-count">{countLine}</span>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="files"
    role="listbox"
    aria-label="Changed files"
    aria-multiselectable="true"
    tabindex="0"
    aria-activedescendant={activeRow !== null ? `cf-${uid}-${activeRow}` : undefined}
    bind:this={scroller}
    bind:clientHeight={height}
    onscroll={() => (top = scroller!.scrollTop)}
    onkeydown={onListKeydown}
    oncontextmenu={onListContextMenu}
    data-testid="commit-files"
    data-diff-list="worktree"
  >
    {#if readError !== null}
      <!-- Said once, here; a list read before stays under it. -->
      <div class="read-error" role="alert" data-testid="commit-read-error">
        <span class="read-why">
          <strong>{files === null ? "Could not read the changed files." : "Could not refresh the changed files."}</strong>
          {readError}
        </span>
        <button class="retry" aria-busy={reading} onclick={retry} data-testid="commit-read-retry">Retry</button>
      </div>
    {/if}
    {#if files === null}
      {#if readError === null}<p class="state">Reading the changed files…</p>{/if}
    {:else if files.length === 0}
      <p class="state clean" data-testid="commit-clean">
        <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r="6.3" fill="none" stroke="currentColor" stroke-width="1.4" />
          <path d="m5.3 8.2 1.9 1.9 3.6-3.9" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span>{committedHere ? "All changes committed" : "Nothing to commit"}</span>
      </p>
    {:else}
      <div class="inner" style:height="{layout.total}px">
        {#each shown as f, k (f.path)}
          {@const i = first + k}
          {@const why = blocked(f)}
          {@const on = isTicked(f)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id="cf-{uid}-{i}"
            class="row"
            class:cursor={i === cursor}
            class:current={f.path === current}
            class:off={why !== null}
            class:locked={locked(f)}
            role="option"
            tabindex="-1"
            aria-selected={on}
            aria-current={f.path === current ? "true" : undefined}
            aria-disabled={why !== null || locked(f)}
            aria-label={rowLabel(f)}
            title={rowTitle(f)}
            data-path={f.path}
            data-status={f.status}
            style:transform="translateY({layout.tops[i]}px)"
            onclick={(e) => onRowClick(i, e)}
            onpointerenter={() => hoverDiffFile(diff, origin, asDiffFile(f))}
          >
            <span class="line">
              <!-- The box alone ticks the file; the rest of the row shows its changes. -->
              <span class="hit" title={why ?? (locked(f) ? "Part of the merge: it goes in with it" : on ? "Leave it out of the commit" : "Put it in the commit")}
                ><span class="checkbox box" data-checked={on} aria-hidden="true"></span></span
              >
              <span class="status s-{f.status === '?' ? 'N' : f.status}" aria-hidden="true">{f.status === "?" ? "?" : f.status}</span>
              <span class="path" class:deleted={f.status === "D"}>
                {#if f.origPath !== null}
                  <MiddleText class="old" text={f.origPath} keep={keepOf(f.origPath)} title={null} dimThrough="/" /><span class="arrow">→</span>
                {/if}
                <MiddleText text={f.path} keep={keepOf(f.path)} title={null} dimThrough="/" />
              </span>
            </span>
            {#if why !== null}
              <span class="why">{why}</span>
            {/if}
          </div>
        {/each}
      </div>
      {#if truncated}
        <p class="more" data-testid="commit-truncated">
          Only the first 5,000 changed files are listed. Commit these, and the rest come next.
        </p>
      {/if}
    {/if}
  </div>

  <div class="compose">
    <!-- Scrolls when the panel is short: the buttons below it stay in the panel. -->
    <div class="compose-body">
    <div class="label-row">
      <label class="field-label" for="cm-{uid}">Message</label>
      <span class="row-end">
        {#if writing !== null}
          <button type="button" class="mini-link" data-testid="commit-ai-cancel" onclick={stopWriting}>Cancel</button>
        {:else}
          {#if undo !== null}
            <button
              type="button"
              class="mini-link"
              title="Put back the message it replaced ({isMac() ? '⌘Z' : 'Ctrl+Z'} in the message)"
              data-testid="commit-ai-undo"
              onclick={undoGenerated}>Undo</button
            >
          {/if}
          <span
            class="gauge"
            class:over={subject.length > SUBJECT_MAX}
            title="The first line is the summary; {SUBJECT_MAX} characters fit everywhere">{subject.length}/{SUBJECT_MAX}</span
          >
        {/if}
        <AiGenerate
          bind:this={aiControl}
          kind="commit"
          blocked={aiBlocked}
          running={writing !== null}
          onrun={() => void writeMessage()}
          oncancel={stopWriting}
          testid="commit-ai"
        />
      </span>
    </div>
    <textarea
      id="cm-{uid}"
      class="text-input message"
      class:writing={writing !== null}
      rows="4"
      placeholder={writing !== null ? "Writing a message…" : merging ? `Merge ${stopped?.incoming ?? "branch"}` : "Summary of the change"}
      spellcheck="true"
      bind:value={message}
      bind:this={field}
      readonly={pending !== null || writing !== null}
      aria-busy={writing !== null}
      oninput={() => (job.failure = null)}
      onkeydown={onMessageKeydown}
      data-testid="commit-message"
    ></textarea>
    {#if restored}
      <p class="kept" data-testid="commit-kept">
        Kept from before gg was closed.
        <button type="button" class="mini-link" data-testid="commit-kept-discard" onclick={() => (message = "")}>Discard</button>
      </p>
    {/if}
    {#if aiFailure !== null && writing === null}
      <AiProblem failure={aiFailure} repoId={view.repoId} onretry={() => void writeMessage()} testid="commit-ai-problem" />
    {/if}
    </div>
    {#if active}
      <div class="footer" data-testid="commit-footer">
      <div class="buttons">
        <button
          class="button primary"
          disabled={reason !== null || pending !== null || writing !== null}
          title="{amending
            ? 'Replace the last commit: its changes and the ticked files, with this message'
            : emptyCommit
              ? 'Make an empty commit'
              : 'Commit the ticked files'} ({COMMIT_KEYS})"
          onclick={() => void commit(false)}
          data-testid="commit-button"
          >{pending === "commit" ? (amending ? "Amending…" : "Committing…") : amending ? "Amend" : "Commit"}</button
        >
        {#if pushTo !== null && !amending}
          <button
            class="button"
            disabled={reason !== null || pushReason !== null || pending !== null || writing !== null}
            onclick={() => void commit(true)}
            data-testid="commit-push-button"
          >
            {#if pending === "push"}
              Committing and pushing…
            {:else if "remote" in pushTo}
              <span class="push-label">Commit & Push to <MiddleText text="{pushTo.remote}/{pushTo.branch}" keep={12} /></span>
            {:else}
              Commit & Push
            {/if}
          </button>
        {/if}
      </div>
      {#if emptyOffered || amendOffered}
        <div class="options">
          {#if amendOffered}
            <label
              class="empty-row"
              title="The commit takes the place of the last one: its changes and the ticked files together, with this message"
            >
              <input
                class="checkbox"
                type="checkbox"
                checked={amend}
                onchange={(e) => void setAmend(e.currentTarget.checked)}
                disabled={pending !== null || writing !== null}
                data-testid="commit-amend"
              />
              <span>Amend last commit</span>
            </label>
          {/if}
          {#if emptyOffered}
            <label class="empty-row" title="A commit that changes no file (git commit --allow-empty), to run CI again, say">
              <input
                class="checkbox"
                type="checkbox"
                bind:checked={allowEmpty}
                disabled={pending !== null}
                data-testid="commit-empty"
              />
              <span>Commit with no changes</span>
            </label>
          {/if}
        </div>
      {/if}
      {#if saidReason !== null && pending === null}
        <p class="reason" data-testid="commit-reason">
          <svg width="13" height="13" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="6.3" fill="none" stroke="currentColor" stroke-width="1.4" />
            <path d="M8 7.2v3.9" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
            <circle cx="8" cy="4.9" r="0.95" fill="currentColor" />
          </svg>
          <span>{saidReason}</span>
        </p>
      {/if}
      </div>
    {/if}
  </div>

  <!-- What the branch's commits change, from where it left its base (none for the default
       branch, a detached HEAD, no base known). -->
  <CommittedFiles {view} {path} {dirty} />
</div>

<style>
  .commit {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }

  /* The worktree shown, when it is not the active one: a line under the panel's tabs. */
  .for {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 30px;
    padding: 0 4px 0 12px;
    border-bottom: 1px solid var(--border);
    color: var(--text);
    font-size: var(--fs-sm);
    font-weight: 600;
  }

  .for .folder {
    flex: none;
    color: var(--text-faint);
  }

  .for :global(.for-name) {
    flex: 1 1 auto;
    min-width: 0;
  }

  .for .icon-btn {
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 5px;
  }

  .banner .blocked {
    display: block;
    margin-top: 4px;
  }

  .elsewhere,
  .banner {
    flex: none;
    max-height: 30%;
    overflow-y: auto;
    margin: 10px 10px 2px;
    padding: 9px 11px;
    border-radius: var(--radius);
    font-size: var(--fs-sm);
    line-height: 1.45;
  }

  .elsewhere .why {
    font-size: var(--fs-xs);
  }

  .elsewhere {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    color: var(--text-muted);
  }

  .banner {
    border: 1px solid color-mix(in srgb, var(--warning) 40%, transparent);
    background: color-mix(in srgb, var(--warning) 8%, transparent);
    color: var(--text);
  }

  .all {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: none;
    height: 30px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
  }

  .all .checkbox:indeterminate {
    border-color: var(--accent);
    background: var(--accent);
  }

  .all .checkbox:indeterminate::before {
    height: 2px;
    clip-path: none;
    transform: scale(1);
  }

  .count {
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 550;
  }

  .files {
    position: relative;
    flex: 1 1 0;
    min-height: 72px;
    overflow: auto;
    outline: none;
  }

  .files:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus-ring);
  }

  .inner {
    position: relative;
    contain: strict;
    width: 100%;
    margin: 3px 0;
  }

  .state,
  .more {
    padding: 12px;
    color: var(--text-faint);
    font-size: var(--fs-sm);
    line-height: 1.45;
  }

  .more {
    padding-top: 6px;
    color: var(--text-muted);
  }

  .row {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-height: 26px;
    padding: 0 10px 0 12px;
    font-size: var(--fs-sm);
    cursor: default;
  }

  .row:hover {
    background: var(--bg-hover);
  }

  .files:focus-visible .row.cursor {
    background: var(--bg-selected);
    box-shadow: inset 2px 0 0 var(--accent);
  }

  /* The file whose changes show, where the graph is: marked whether or not the list has the
     focus (its bar beside the keys' ring when it does). */
  .row.current {
    background: var(--bg-selected);
  }

  .row.current .path {
    font-weight: 600;
  }

  /* The box's own hit area: the row's left edge to the status letter, the row's height. */
  .hit {
    display: inline-grid;
    place-items: center;
    flex: none;
    align-self: stretch;
    margin: 0 -4px 0 -12px;
    padding: 0 4px 0 12px;
  }

  .hit:hover .box:not([data-checked="true"]) {
    border-color: var(--accent);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 26px;
    min-width: 0;
  }

  .box {
    flex: none;
  }

  .off .box {
    opacity: 0.45;
  }

  .locked .box {
    opacity: 0.6;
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

  /* The details panel's file colours (ChangedFiles): A green, M amber, D red, R blue. */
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
    flex: 1 1 auto;
    min-width: 0;
    white-space: nowrap;
  }

  .path :global(.mid) {
    flex: 0 1 auto;
  }

  .path :global(.old),
  .arrow {
    color: var(--text-muted);
  }

  /* Both sides of a rename give way alike, each keeping its file name. */
  .path :global(.old) {
    flex: 0 1 auto;
  }

  .arrow {
    flex: none;
  }

  .deleted :global(.mid:last-child) {
    color: var(--text-muted);
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--danger) 55%, transparent);
  }

  .off .path {
    color: var(--text-muted);
  }

  .why {
    margin: -6px 0 0 46px;
    padding-bottom: 3px;
    overflow: hidden;
    color: var(--text-faint);
    font-size: var(--fs-xs);
    line-height: 13px;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  /* Gives way when the panel is short: the message and what is under it scroll in their own
     region (never below 56 px), the buttons stay. */
  .compose {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    min-height: 0;
    gap: 6px;
    padding: 10px 12px 12px;
    border-top: 1px solid var(--border);
  }

  .compose-body {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    gap: 6px;
    min-height: 56px;
    overflow-y: auto;
    /* Room inside the scroller for the field's focus ring and the AI button's hit area. */
    margin: -6px;
    padding: 6px;
  }

  .footer {
    display: flex;
    flex-direction: column;
    flex: none;
    gap: 6px;
  }

  .read-error {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 8px 12px 2px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
    line-height: 1.45;
  }

  .read-why {
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .read-why strong {
    color: var(--text);
    font-weight: 600;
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

  .retry:hover:not(:disabled) {
    text-decoration: underline;
  }

  .retry:disabled {
    color: var(--text-faint);
  }

  .retry:focus-visible {
    border-radius: 3px;
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  /* Nothing to commit: one quiet line. */
  .state.clean {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--text-muted);
  }

  .state.clean svg {
    flex: none;
    color: var(--success);
  }

  .label-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }

  .label-row .field-label {
    margin: 0;
  }

  /* The gauge (or Undo, Cancel) and the AI button: one line, as tall as the button, so
     nothing moves when it turns into a spinner. */
  .row-end {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    margin: -4px -4px -4px 0;
  }

  .mini-link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: var(--fs-xs);
    font-weight: 550;
  }

  .mini-link:hover {
    text-decoration: underline;
  }

  .mini-link:focus-visible {
    border-radius: 3px;
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .kept {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }

  /* Locked while the tool writes: as it looks, a little quieter. */
  .message.writing {
    color: var(--text-muted);
    cursor: progress;
  }

  .gauge {
    color: var(--text-faint);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
  }

  .gauge.over {
    color: var(--warning);
    font-weight: 600;
  }

  .message {
    min-height: 76px;
    font-size: var(--fs-sm);
  }

  .buttons {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 4px;
  }

  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    height: 28px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font-size: var(--fs-sm);
    font-weight: 550;
    white-space: nowrap;
    transition:
      background-color 80ms linear,
      border-color 80ms linear;
  }

  .button.small {
    height: 26px;
  }

  .button:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .button:active:not(:disabled) {
    background: var(--bg-pressed);
  }

  .button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .button:disabled {
    border-color: var(--border);
    background: transparent;
    color: var(--text-faint);
  }

  .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
  }

  .primary:hover:not(:disabled) {
    border-color: var(--accent-hover);
    background: var(--accent-hover);
  }

  .primary:disabled {
    border-color: var(--border-strong);
    background: var(--bg-pressed);
    color: var(--text-faint);
  }

  .push-label {
    display: inline-flex;
    gap: 0.3em;
    min-width: 0;
    overflow: hidden;
  }

  .options {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 16px;
  }

  .empty-row {
    display: flex;
    align-items: center;
    gap: 7px;
    width: fit-content;
    margin-top: 2px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
    cursor: default;
    user-select: none;
  }

  .reason {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--fs-xs);
    line-height: 1.45;
  }

  .reason svg {
    flex: none;
    margin-top: 1.5px;
    color: var(--text-faint);
  }
</style>
