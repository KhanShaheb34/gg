// The side panel and its worktree list: whether the panel shows (per repository, kept by the
// core in RepoPrefs.sidePanel), its width (one for the app, in localStorage), its tab (Commit or
// Worktrees, the last one used), which worktree is selected in the list, the switch underway,
// and what its rows and menus do. It is docked beside the graph down to DOCK_MIN_W (at its
// least width below NARROW_W); in a window narrower than that it lies over the graph instead of
// taking room from it, and shows only when asked for in this session.

import CreateWorktreeDialog, { type CreateFrom } from "../components/dialogs/CreateWorktreeDialog.svelte";
import DeleteWorktreeDialog from "../components/dialogs/DeleteWorktreeDialog.svelte";
import PushDialog from "../components/dialogs/PushDialog.svelte";
import StashSaveDialog from "../components/dialogs/StashSaveDialog.svelte";
import { shortHash } from "../format";
import { api } from "../ipc";
import { openExternal } from "./editor";
import { shown } from "../menus/common";
import { pickPullRequest } from "../menus/dispatch";
import { uncommittedMenu } from "../menus/stashMenu";
import { worktreeMenu, worktreePanelMenu } from "../menus/worktreeMenu";
import type { RepoSnapshot, WorktreeInfo } from "../types";
import { app, reportError, toast } from "./app.svelte";
import { runOp } from "./ops.svelte";
import { openMenu, showDialog } from "./overlays.svelte";
import { PanelState, type SideTab } from "./panelState.svelte";
import { findRepoView, type RepoView } from "./repo.svelte";

/** Least, greatest and first width of the panel, px. */
export const SIDE_MIN_W = 240;
export const SIDE_MAX_W = 480;
export const SIDE_DEFAULT_W = 300;
/** Narrower windows lay the panel over the graph rather than squeezing it. */
export const DOCK_MIN_W = 840;
/** Narrower windows dock the panel at its least width, and the toolbar shows its toggles as icons. */
export const NARROW_W = 1000;

const STORAGE_KEY = "gg.side.v1";

function readWidth(): number {
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    const width = raw && typeof raw === "object" ? (raw as Record<string, unknown>).width : undefined;
    if (typeof width === "number" && Number.isFinite(width)) return clampWidth(width);
  } catch {
    // The default, then.
  }
  return SIDE_DEFAULT_W;
}

/** The worktrees of `snap` in the side panel's order: the main one first, then as git lists them. */
export function listedWorktrees(snap: RepoSnapshot): RepoSnapshot["worktrees"] {
  return [...snap.worktrees].sort((a, b) => Number(b.isMain) - Number(a.isMain));
}

/** `width` kept between the panel's least and greatest widths. */
export function clampWidth(width: number): number {
  return Math.round(Math.min(SIDE_MAX_W, Math.max(SIDE_MIN_W, width)));
}

/** The panel as the whole app has it. */
export const sidePanel = $state({
  /** Width the user chose, px. */
  width: SIDE_DEFAULT_W,
  /** The window's width, px (set by the app shell). */
  windowW: typeof window === "undefined" ? 1280 : window.innerWidth,
  /** Shown over the graph in a narrow window: asked for in this session. */
  overlayOpen: false,
});
sidePanel.width = typeof localStorage === "undefined" ? SIDE_DEFAULT_W : readWidth();

/** Saves the width the user chose. */
export function saveWidth(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ width: sidePanel.width }));
  } catch {
    // Kept until the window closes.
  }
}

/** The panel sits beside the graph (a wide enough window), rather than over it. */
export function docked(): boolean {
  return sidePanel.windowW >= DOCK_MIN_W;
}

/** The panel's width docked: the user's, or its least in a window narrower than NARROW_W. */
export function dockedWidth(): number {
  return sidePanel.windowW < NARROW_W ? SIDE_MIN_W : sidePanel.width;
}

/** Commit messages being written, by worktree path, while the app runs (closed panels keep theirs). */
export const commitDrafts = new Map<string, string>();

/**
 * Shows the commit panel of worktree `path` of `view`'s repository (the active one when
 * omitted) on the side panel's Commit tab, which shows, with the focus in its message.
 */
export function openCommit(view: RepoView, path?: string): void {
  const state = panelState(view.repoId);
  state.commitFor = path ?? view.snapshot.activeWorktree;
  state.tab = "commit";
  state.commitFocus++;
  setPanelShown(view.repoId, true);
}

/**
 * From the commit panel to the worktree list (Escape there, or a commit that left nothing),
 * with its worktree selected and the focus in the list.
 */
export function closeCommit(view: RepoView): void {
  const state = panelState(view.repoId);
  leaveCommit(view);
  state.tab = "worktrees";
  state.focusRequest++;
}

/**
 * The Commit tab lets go of its worktree, which is selected in the list: shown again, the tab
 * holds the active worktree's commit panel.
 */
function leaveCommit(view: RepoView): void {
  const state = panelState(view.repoId);
  const path = state.commitFor;
  if (path !== null && view.snapshot.worktrees.some((w) => w.path === path)) state.selected = path;
  state.commitFor = null;
}

/**
 * The Commit tab of `view`'s side panel, shown, holds the worktree it shows (the active one,
 * when none was asked for): a worktree made active under it does not change what it commits;
 * it offers to make its own active again. (The app calls this whenever the tab shows.)
 */
export function holdCommit(view: RepoView): void {
  const state = panelState(view.repoId);
  if (sideShows(view) === "commit" && state.commitFor === null && view.snapshot.activeWorktree) {
    state.commitFor = view.snapshot.activeWorktree;
  }
}

/**
 * The path of the worktree whose commit panel the Commit tab of `view`'s side panel holds:
 * the one it holds, else the active one ("" before the repository is read).
 */
export function commitPath(view: RepoView): string {
  return panelState(view.repoId).commitFor ?? view.snapshot.activeWorktree;
}

/**
 * The worktree whose commit panel the Commit tab of `view`'s side panel holds, or null while
 * it is not listed (yet). Whether the panel shows it is `sideShows`'s.
 */
export function committingIn(view: RepoView): WorktreeInfo | null {
  const path = commitPath(view);
  return view.snapshot.worktrees.find((w) => w.path === path) ?? null;
}

/** What `view`'s side panel shows now: nothing, or one of its tabs. */
export function sideShows(view: RepoView): "hidden" | SideTab {
  return panelShown(view.repoId) ? panelState(view.repoId).tab : "hidden";
}

/**
 * Shows tab `tab` of `view`'s side panel (and the panel). The Worktrees tab is the way back
 * from a commit panel, as its Back button was: its worktree is selected in the list, and the
 * Commit tab holds the active worktree's again. `focus`: the focus goes into the list.
 */
export function showSideTab(view: RepoView, tab: SideTab, focus = false): void {
  const state = panelState(view.repoId);
  if (tab === "worktrees") leaveCommit(view);
  state.tab = tab;
  setPanelShown(view.repoId, true, focus && tab === "worktrees");
}

/** A panel state for a repository with no view (never shown). */
const NO_PANEL = new PanelState(null);

/** Repository `repoId`'s panel state (made with its view). */
export function panelState(repoId: number): PanelState {
  return findRepoView(repoId)?.panel ?? NO_PANEL;
}

/** Whether repository `repoId`'s side panel shows now. */
export function panelShown(repoId: number): boolean {
  return docked() ? panelState(repoId).shownPref : sidePanel.overlayOpen;
}

/**
 * Shows or hides repository `repoId`'s side panel (toggles without `show`). Docked, the choice
 * is remembered for the repository; over the graph, for this session only. `focus`: once
 * shown, the focus goes into its list.
 */
export function setPanelShown(repoId: number, show?: boolean, focus = false): void {
  const state = panelState(repoId);
  const next = show ?? !panelShown(repoId);
  if (docked()) {
    state.chosen = true;
    if (state.shownPref !== next) {
      state.shownPref = next;
      api.setRepoPrefs(repoId, { sidePanel: next }).catch((e: unknown) => reportError(e, "Could not remember the side panel"));
    }
  } else {
    sidePanel.overlayOpen = next;
  }
  if (next && focus) state.focusRequest++;
}

/**
 * Makes worktree `path` of repository `repoId` the active one. Its row shows the switch at
 * once; the core's refusal (an operation runs) is said.
 */
export async function makeActive(repoId: number, path: string, view: RepoView | undefined): Promise<void> {
  const state = panelState(repoId);
  if (state.switching !== null) return;
  state.switching = path;
  try {
    const snapshot = await api.setActiveWorktree(repoId, path);
    await view?.applySnapshot(snapshot);
  } catch (e) {
    reportError(e, "Could not make that worktree active");
  } finally {
    state.switching = null;
  }
}

/**
 * Makes worktree `wt` of `view`'s repository the active one, as ⌘⌥1…9 and the branch picker
 * ask: nothing for the active one; one whose folder is missing is said, not tried.
 */
export function activateWorktree(view: RepoView, wt: WorktreeInfo): void {
  if (wt.active) return;
  if (wt.prunable) {
    toast("info", `${wt.branch ?? shortHash(wt.head ?? "")} cannot be made active: its folder is missing.`);
    return;
  }
  void makeActive(view.repoId, wt.path, view);
}

/**
 * Selects worktree `wt` in the list and shows its HEAD in the graph: scrolled to the middle
 * and selected. A HEAD the graph does not show (filtered out) is said.
 */
export async function revealWorktree(view: RepoView, wt: WorktreeInfo): Promise<void> {
  panelState(view.repoId).selected = wt.path;
  if (wt.head === null) return;
  let index: number | null;
  try {
    index = await api.findRow(view.repoId, wt.head);
  } catch {
    return;
  }
  if (panelState(view.repoId).selected !== wt.path) return; // another one chosen meanwhile
  if (index === null) {
    toast("info", `The commit ${wt.branch === null ? "it is on" : `of ${shown(wt.branch)}`} is not in the graph as filtered.`);
    return;
  }
  await view.selectRow(index, true, { hash: wt.head });
}

/** Opens the Create worktree dialog for repository `snap`, starting `from` a branch, a commit or HEAD. */
export function openCreateWorktree(snap: RepoSnapshot, from: CreateFrom): void {
  showDialog(CreateWorktreeDialog, {
    repoId: snap.repoId,
    from,
    branches: snap.branches,
    worktrees: snap.worktrees,
    homeDir: app.homeDir,
  });
}

/** What the panel's add button starts from: a new branch at HEAD. */
function fromHead(snap: RepoSnapshot): CreateFrom | null {
  if (snap.head.hash === null) return null;
  return { kind: "head", hash: snap.head.hash, branch: snap.head.branch };
}

/** The panel's own menu (add, prune) at `at`. */
export function openPanelMenu(view: RepoView, at: { x: number; y: number }, keyboard: boolean): void {
  const snap = view.snapshot;
  openMenu(at, worktreePanelMenu(snap), (id) => {
    if (id === "add") addWorktree(view.snapshot);
    else if (id === "prune") runOp(view.repoId, { op: "worktree_prune" }).catch(() => {}); // reported by runOp
  }, { keyboard, repoId: view.repoId });
}

/**
 * The Commit tab's own menu (its ⋯ button) at `at`: Stash changes…, as the graph's
 * uncommitted row offers it, for the worktree the tab shows when it is the active one.
 */
export function openCommitMenu(view: RepoView, path: string, at: { x: number; y: number }, keyboard: boolean): void {
  const snap = view.snapshot;
  const items = uncommittedMenu(snap).map((it) => {
    if (!("id" in it) || it.disabledReason) return it;
    if (path !== snap.activeWorktree) return { ...it, disabledReason: "Make this worktree active to stash its changes" };
    if (snap.status.changed + snap.status.untracked === 0) return { ...it, disabledReason: "No changes to stash" };
    return it;
  });
  openMenu(at, items, (id) => {
    if (id === "stash.save") {
      const now = view.snapshot;
      showDialog(StashSaveDialog, { repoId: now.repoId, untracked: now.status.untracked, worktree: now.activeWorktree });
    }
  }, { keyboard, repoId: view.repoId });
}

/** The add button: the Create worktree dialog at HEAD. */
export function addWorktree(snap: RepoSnapshot): void {
  const from = fromHead(snap);
  if (from === null) toast("info", "The repository has no commits yet: there is nothing to check out in a worktree.");
  else openCreateWorktree(snap, from);
}

/**
 * Opens the menu of worktree `wt` at `at`. Its items act on the snapshot it was built from;
 * it closes when the worktree is no longer listed.
 */
export function openWorktreeMenu(view: RepoView, wt: WorktreeInfo, at: { x: number; y: number }, keyboard: boolean): void {
  const snap = view.snapshot;
  openMenu(at, worktreeMenu(wt, snap), (id) => pickWorktree(id, view, wt, snap), {
    keyboard,
    repoId: view.repoId,
    alive: async () => view.snapshot.worktrees.some((w) => w.path === wt.path),
  });
}

function pickWorktree(id: string, view: RepoView, wt: WorktreeInfo, snap: RepoSnapshot): void {
  switch (id) {
    case "make_active":
      void makeActive(view.repoId, wt.path, view);
      return;
    case "commit":
      openCommit(view, wt.path);
      return;
    case "open.editor":
    case "open.terminal":
    case "open.reveal": {
      const target = id === "open.editor" ? "editor" : id === "open.terminal" ? "terminal" : "reveal";
      void openExternal(view.repoId, { target, path: wt.path });
      return;
    }
    case "push":
      if (wt.branch !== null) {
        showDialog(PushDialog, { repoId: view.repoId, branch: wt.branch, upstream: wt.upstream?.name ?? null, remotes: snap.remotes });
      }
      return;
    case "pr.open":
    case "pr.create":
      if (wt.branch !== null) pickPullRequest(id, wt.branch, wt.pr, snap);
      return;
    case "copy.path":
      navigator.clipboard.writeText(wt.path).then(
        () => toast("info", "Copied the path."),
        () => toast("error", "Could not copy the path."),
      );
      return;
    case "delete":
      showDialog(DeleteWorktreeDialog, { repoId: view.repoId, worktree: wt, homeDir: app.homeDir });
      return;
  }
}
