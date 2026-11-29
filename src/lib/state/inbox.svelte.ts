// The Pull requests page across repositories: whether it shows (app.inboxOpen), the list as
// last known (what gg kept shows at once; gh is asked again behind it, the list first, then the
// details of the rows that show), how it is grouped (kept in gg's config), what is unfolded,
// the pull request whose page is open (kept while the app runs: going to its repository and
// back finds it there), pins, and what that page offers: going to the repository it is open in, checking out
// its branch there (gg's own checkout, only when asked), cloning it, its details and writes
// (PullRequestView, through inboxPrSource).
//
// gh is asked only while the page shows: when it opens (unless asked in the last 30 s), when
// the window comes back to the front (unless asked in the last 2 minutes), and on Refresh. The
// core asks gh at most once every 10 s whatever the page does.

import { api } from "../ipc";
import { inboxKey, layoutOf, shownPrs, type Toggle, type Unfolded } from "../inbox";
import { prRepoOf } from "../prDetails";
import type { InboxGroupBy, InboxPr, InboxRepoMatch, PrFiles, PrInbox, PullRequest } from "../types";
import { activate, app, reportError, toast } from "./app.svelte";
import { openWebPage } from "./editor";
import { loadDetailsWith } from "./prDetails.svelte";
import type { PrTarget } from "./prCompose.svelte";
import { PrCompose } from "./prDrafts.svelte";
import type { PrSource } from "./prSource.svelte";
import { checkOutBranch } from "../menus/checkout";
import { runOp } from "./ops.svelte";
import { findRepoView } from "./repo.svelte";
import { activateWorktree } from "./worktrees.svelte";

/** Least time between two loads the page asks for when it opens, and when the window comes back. */
export const OPEN_FLOOR_MS = 30_000;
export const FOCUS_FLOOR_MS = 120_000;

export const inbox = $state({
  /** The page as last known: what gg kept, then each load's answer. */
  data: null as PrInbox | null,
  /** A load the user would see is out (the Refresh button turns). */
  loading: false,
  /** Why the core could not be asked at all (gh's own failures are in `data`). */
  error: null as string | null,
  /** When gh was last asked (Date.now()); 0: never in this run. */
  askedAt: 0,
  /** The key of the row selected in the list. */
  cursor: null as string | null,
  /** The pull request whose page shows; null: the list. */
  pr: null as InboxPr | null,
  /** The pull request's page just left for the list (forward goes back to it). */
  forward: null as InboxPr | null,
  /** Grows with each Refresh: the open pull request's details load again. */
  refreshTick: 0,
  /** The list's scroll position, kept while a pull request's page shows and the page is away. */
  scrollTop: 0,
  /** What is unfolded (while the app runs): the old ones, repositories' older ones, the repositories with only old ones. */
  unfolded: { older: false, repos: [] as string[], moreRepos: false },
  /** How the list is grouped (as the core keeps it; changed here at once). */
  groupBy: "role" as InboxGroupBy,
});

/** What is unfolded, as the list's layout takes it. */
export function unfoldedNow(): Unfolded {
  const u = inbox.unfolded;
  return { older: u.older, repos: new Set(u.repos), moreRepos: u.moreRepos };
}

/** The page's rows as they would show now (for what to read the details of). */
function shownNow(): InboxPr[] {
  const data = inbox.data;
  if (!data) return [];
  return shownPrs(layoutOf(data.prs, inbox.groupBy, Date.now(), unfoldedNow(), data.pins).rows);
}

/** Takes the core's page: the list, its grouping as kept. */
/** The user chose a grouping in this run: answers asked for before it do not undo it. */
let groupChosen = false;

/** The version of the page last shown: an answer built before it is older, and left out. */
let shownVersion = -1;

function take(data: PrInbox): void {
  // Answers may come back in another order than asked (a pin's, a load's, the details').
  if (data.version < shownVersion) return;
  shownVersion = data.version;
  inbox.data = data;
  if (groupChosen) data.groupBy = inbox.groupBy;
  else inbox.groupBy = data.groupBy ?? "role";
  // The open pull request as the page has it now (a new title, checks), if still there.
  if (inbox.pr) inbox.pr = data.prs.find((p) => p.key === inbox.pr!.key) ?? inbox.pr;
}

/** Keys whose details are being read. */
const reading = new Set<string>();
/** Keys a read was asked again for while one ran (a list reloaded meanwhile): read again once it ends. */
const again = new Set<string>();

/**
 * Reads the details (state, checks, review decision, activity) of `prs`, or of the rows that
 * show; `all`: again for those read before too (after the list reloads); else only those not
 * read yet. One request for them all (the core batches them per host).
 */
export async function fillDetails(prs: InboxPr[] = shownNow(), all = false): Promise<void> {
  // Only while the page shows; what is left is read when it shows again.
  if (!app.inboxOpen) return;
  const wanted = prs.filter((p) => all || !p.details);
  // One being read already, its read begun before this list: read again once it ends.
  if (all) wanted.filter((p) => reading.has(p.key)).forEach((p) => again.add(p.key));
  const keys = wanted.filter((p) => !reading.has(p.key)).map((p) => p.key);
  if (keys.length === 0) return;
  keys.forEach((k) => reading.add(k));
  try {
    take(await api.prInboxDetails(keys));
  } catch {
    // The rows say nothing more until the next try.
  } finally {
    keys.forEach((k) => reading.delete(k));
  }
  const rerun = keys.filter((k) => again.delete(k));
  if (rerun.length > 0 && inbox.data) {
    void fillDetails(
      inbox.data.prs.filter((p) => rerun.includes(p.key)),
      true,
    );
  }
}

/** Groups the list `by` (kept in gg's config); the rows it shows have their details read. */
let groupSeq = 0;

export function setGroupBy(by: InboxGroupBy): void {
  const before = { by: inbox.groupBy, chosen: groupChosen };
  const mine = ++groupSeq;
  groupChosen = true;
  inbox.groupBy = by;
  if (inbox.data) inbox.data.groupBy = by;
  api.prInboxGroupBy(by).catch((e: unknown) => {
    // Not kept: said, and (when no later choice was made) the grouping kept before is back.
    reportError(e, "Could not keep the grouping");
    if (mine !== groupSeq) return;
    inbox.groupBy = before.by;
    groupChosen = before.chosen;
    if (inbox.data) inbox.data.groupBy = before.by;
  });
  void fillDetails();
}

/** Folds or unfolds what `t` names; the rows it shows have their details read. */
export function toggle(t: Toggle): void {
  const u = inbox.unfolded;
  if (t.kind === "older") u.older = !u.older;
  else if (t.kind === "repos") u.moreRepos = !u.moreRepos;
  else u.repos = u.repos.includes(t.repo) ? u.repos.filter((r) => r !== t.repo) : [...u.repos, t.repo];
  void fillDetails();
}

/** Pins `pr` to the top (or unpins it), kept in gg's config. */
export async function setPinned(pr: InboxPr, pinned: boolean): Promise<void> {
  try {
    take(await api.prInboxPin(pr.key, pinned));
  } catch (e) {
    reportError(e, pinned ? "Could not pin the pull request" : "Could not unpin the pull request");
    return;
  }
  // A pinned one shows whatever its age: its details too.
  if (pinned) void fillDetails();
}

let kept = false;

/** Shows the page: what gg kept at once, then gh is asked (unless it was in the last 30 s). */
export function openInbox(): void {
  app.inboxOpen = true;
  if (!kept) {
    kept = true;
    void api
      .prInbox(false)
      .then((data) => {
        // A load that answered meanwhile is newer.
        if (inbox.data === null) take(data);
        void fillDetails();
      })
      .catch(() => {});
  } else {
    // What was left unread while the page was away (it is read only while it shows).
    void fillDetails();
  }
  void refreshInbox("open");
}

/**
 * Puts the page away: the active repository shows again (or the welcome page). What it showed
 * (a pull request's page, the list's place) is there when it comes back.
 */
export function closeInbox(): void {
  app.inboxOpen = false;
}

/** The page's shortcut: shows it, or from it, goes back. */
export function toggleInbox(): void {
  if (app.inboxOpen) closeInbox();
  else openInbox();
}

/** Asks gh for the page again, for `why`: when it opens and on focus only past their floors; on Refresh always. */
export async function refreshInbox(why: "open" | "focus" | "user"): Promise<void> {
  if (!app.inboxOpen) return;
  const since = Date.now() - inbox.askedAt;
  if (why === "open" && since < OPEN_FLOOR_MS) return;
  if (why === "focus" && since < FOCUS_FLOOR_MS) return;
  if (why === "user") inbox.refreshTick++;
  if (inbox.loading) return;
  inbox.loading = true;
  inbox.askedAt = Date.now();
  try {
    take(await api.prInbox(true));
    inbox.error = null;
  } catch (e) {
    inbox.error = e instanceof Error ? e.message : String(e);
    return;
  } finally {
    inbox.loading = false;
  }
  // The list is there; the details of the rows it shows (and the open one's) come after.
  const shown = shownNow();
  const open = inbox.pr;
  void fillDetails(open && !shown.some((p) => p.key === open.key) ? [...shown, open] : shown, true);
}

/** Opens `pr`'s page, recording it as seen (its activity marker goes). */
export function showInboxPr(pr: InboxPr): void {
  inbox.cursor = pr.key;
  inbox.pr = pr;
  // Another page now: nothing to go forward to.
  inbox.forward = null;
  if (!pr.details) void fillDetails([pr]);
  if (pr.activity !== "none") {
    const listed = inbox.data?.prs.find((p) => p.key === pr.key);
    if (listed) listed.activity = "none";
  }
  api.prInboxSeen(pr.key).catch(() => {});
}

/**
 * Shows gg's own page of `pr`, a pull request of an open repository's (its marker in the graph
 * or on a worktree's row): as the Pull requests page has it when it lists it, else made from
 * what the marker knows (its details are read when the page shows). False when its page's
 * address does not name a repository (the caller opens the browser then).
 */
export function openPrPage(pr: PullRequest): boolean {
  const repo = prRepoOf(pr.url);
  if (!repo || repo.number !== pr.number) return false;
  const key = `${repo.host}/${repo.owner}/${repo.name}#${repo.number}`.toLowerCase();
  const listed = inbox.data?.prs.find((p) => p.key === key);
  const made: InboxPr = listed ?? {
    key,
    group: "mine",
    host: repo.host,
    owner: repo.owner,
    name: repo.name,
    number: pr.number,
    title: pr.title,
    url: pr.url,
    draft: pr.state === "draft",
    head: pr.head,
    base: pr.base,
    headRepo: null,
    cross: false,
    author: null,
    updatedAtMs: null,
    checks: "none",
    review: "none",
    mentioned: false,
    assigned: false,
    activity: "none",
    state: "open",
    conflict: false,
    comments: null,
    details: false,
    pinned: inbox.data?.pins.includes(key) ?? false,
    listed: false,
  };
  openInbox();
  showInboxPr(made);
  return true;
}

/** Back from a pull request's page to the list (Escape, ⌘[ or ⌘←); ⌘] or ⌘→ goes forward to it again. */
export function backToList(): void {
  if (inbox.pr) inbox.forward = inbox.pr;
  inbox.pr = null;
}

/** Forward again to the pull request's page the list was come back to from, if any. */
export function forwardToPr(): void {
  if (inbox.pr || !inbox.forward) return;
  const to = inbox.data?.prs.find((p) => p.key === inbox.forward!.key) ?? inbox.forward;
  showInboxPr(to);
}

/** `pr` as PullRequestView shows one. */
export function asPullRequest(pr: InboxPr): PullRequest {
  return { number: pr.number, title: pr.title, url: pr.url, state: pr.draft ? "draft" : "open", head: pr.head, base: pr.base };
}

const sources = new Map<string, PrSource>();

/** Where `pr`'s details come from and its writes go: gh, by its repository's name. */
export function inboxPrSource(pr: InboxPr): PrSource {
  const key = inboxKey(pr);
  const known = sources.get(key);
  if (known) return known;
  const { host, owner, name } = pr;
  const load = (number: number, background = false) =>
    loadDetailsWith(key, number, () => api.inboxPrDetails(host, owner, name, number), background);
  const target = (number: number): PrTarget => ({
    number,
    async send(request) {
      const written = await api.inboxPrWrite(host, owner, name, request);
      // No command log for a repository here: the failure says it all (logFrom 0: no Show log).
      return written.done ? null : { error: written.message, logFrom: 0 };
    },
    reload: () => load(number),
  });
  const made: PrSource = {
    key,
    load,
    target,
    // Its repository's own drafts (they are kept by pull request number), in memory only, as
    // the side panel's are.
    compose: new PrCompose(() => key),
    showLog: () => {},
    openPage: (url) => void openWebPage("url", url),
    openLink: (url) => void openWebPage("link", url),
    get refresh() {
      return String(inbox.refreshTick);
    },
    pushed: 0,
    diffHost: null,
  };
  sources.set(key, made);
  return made;
}

const files = new Map<string, { data: PrFiles | null; error: string | null; loading: boolean }>();
const filesState = $state({ tick: 0 });

/** A pull request named by its repository (`key`: as the Pull requests page keys it, `host/owner/name#number`). */
export type PrRef = Pick<InboxPr, "key" | "host" | "owner" | "name" | "number">;

/** What is known of the files of `pr` (read with loadFiles). */
export function filesOf(pr: PrRef): { data: PrFiles | null; error: string | null; loading: boolean } | null {
  void filesState.tick;
  return files.get(pr.key) ?? null;
}

/** Reads the files `pr` changes (when its page shows, and on Refresh); a failure keeps what was shown. */
export async function loadFiles(pr: PrRef): Promise<void> {
  const known = files.get(pr.key) ?? { data: null, error: null, loading: false };
  if (known.loading) return;
  files.set(pr.key, { ...known, loading: true });
  filesState.tick++;
  try {
    const data = await api.inboxPrFiles(pr.host, pr.owner, pr.name, pr.number);
    files.set(pr.key, { data, error: null, loading: false });
  } catch (e) {
    files.set(pr.key, { data: known.data, error: e instanceof Error ? e.message.replace(/^Could not read the files:\s*/, "") : String(e), loading: false });
  }
  filesState.tick++;
}

/** The first open repository (in tab order) that has `pr`'s repository as a remote, if any. */
export async function findOpenRepo(pr: InboxPr): Promise<InboxRepoMatch | null> {
  let found: InboxRepoMatch[];
  try {
    found = await api.inboxRepoMatch(pr.host, pr.owner, pr.name, pr.headRepo);
  } catch {
    return null;
  }
  for (const tab of app.tabs) {
    const m = found.find((f) => f.repoId === tab.repoId);
    if (m) return m;
  }
  return null;
}

/** Shows repository `repoId`'s tab (the page goes). */
export function goToRepo(repoId: number): void {
  closeInbox();
  activate(repoId);
}

/**
 * How `pr`'s head branch can be checked out in the open repository `match` is: it is the
 * current branch already; it is checked out in another worktree (that one is made active);
 * a local branch of its name (`local`); its remote's branch, fetched before (`remote`); or on
 * the remote, not fetched yet (`fetch`: fetched into a local branch first). Null: it cannot
 * be (its head is in a repository that is no remote here, or a local branch of its name is
 * another one's).
 */
export type Checkout =
  | { kind: "current"; branch: string }
  | { kind: "worktree"; branch: string; path: string }
  | { kind: "local"; branch: string }
  | { kind: "remote"; branch: string; remoteBranch: string }
  | { kind: "fetch"; branch: string; remoteBranch: string };

export function checkoutOf(pr: InboxPr, match: InboxRepoMatch): Checkout | null {
  const view = findRepoView(match.repoId);
  if (!view || match.headRemote === null || pr.head === "") return null;
  const snap = view.snapshot;
  const branch = pr.head;
  const remoteBranch = `${match.headRemote}/${branch}`;
  if (snap.branches.includes(branch)) {
    // A fork's branch: only a local branch that follows it is the pull request's.
    if (pr.cross && view.loadedLabel(branch)?.upstream !== remoteBranch) return null;
    if (snap.head.branch === branch) return { kind: "current", branch };
    const wt = snap.worktrees.find((w) => w.branch === branch);
    if (wt) return { kind: "worktree", branch, path: wt.path };
    return { kind: "local", branch };
  }
  if (snap.remoteBranches.includes(remoteBranch)) return { kind: "remote", branch, remoteBranch };
  return { kind: "fetch", branch, remoteBranch };
}

/**
 * Checks out `pr`'s branch in repository `match` as `plan` says, with gg's own operations and
 * their safety (uncommitted changes, a merge in progress): its tab shows first, so what the
 * operation asks or says is seen there.
 */
export async function checkOutInRepo(match: InboxRepoMatch, plan: Checkout): Promise<void> {
  const view = findRepoView(match.repoId);
  if (!view) return;
  goToRepo(match.repoId);
  const worktree = view.snapshot.activeWorktree;
  switch (plan.kind) {
    case "current":
      return;
    case "worktree": {
      const wt = view.snapshot.worktrees.find((w) => w.path === plan.path);
      if (wt) activateWorktree(view, wt);
      return;
    }
    case "local":
      checkOutBranch(match.repoId, plan.branch, worktree);
      return;
    case "remote":
      await runOp(match.repoId, { op: "checkout_remote", remoteBranch: plan.remoteBranch, localName: plan.branch, expectWorktree: worktree }).catch(() => {});
      return;
    case "fetch": {
      let fetched;
      try {
        fetched = await runOp(match.repoId, { op: "fetch_into_local", remoteBranch: plan.remoteBranch, localName: plan.branch });
      } catch {
        return; // reported by runOp
      }
      if (fetched.status !== "done") return;
      checkOutBranch(match.repoId, plan.branch, view.snapshot.activeWorktree);
      return;
    }
  }
}

/** Opens `url` (a pull request's page) in the browser, saying why not when it cannot. */
export function openInBrowser(url: string): void {
  void openWebPage("url", url);
}

/** Reports a failure of the page's own (the core could not be asked). */
export function inboxFailed(e: unknown, what: string): void {
  reportError(e, what);
}

/** Says `message` as a quiet notice. */
export function inboxSays(message: string, note?: string): void {
  toast("info", message, note);
}
