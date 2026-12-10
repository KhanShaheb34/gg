// Operations from the UI: `runOp` sends one request to the core and sees it through: it asks
// the user to confirm the dangers the core finds, applies the repository's new state, and
// shows how it went. The running operation itself is part of the repository's snapshot.

import ConfirmDialog from "../components/dialogs/ConfirmDialog.svelte";
import PullDialog from "../components/dialogs/PullDialog.svelte";
import { api, CoreError } from "../ipc";
import { shown } from "../menus/common";
import type { Confirmed, CoreErrorDto, OpHint, OpOutcome, OpRequest, RepoSnapshot } from "../types";
import { app, dismissToast, notify, reportError, showLog as showLog_, type ToastAction } from "./app.svelte";
import { markStopped } from "./commandLog.svelte";
import { openExternal } from "./editor";
import { closeDialog, openDialog, showDialog } from "./overlays.svelte";
import { findRepoView } from "./repo.svelte";

/**
 * Runs `request` on repository `repoId` (queued behind the operations before it, by the
 * core). When the core finds dangers in it, nothing has run yet: the user is shown them and,
 * on confirming, the request is sent again with them confirmed, each with the token of the
 * state it was shown, as often as the core asks (it asks again, with the state as it
 * is then, if anything it was about changed meanwhile); cancelling ends it there. The
 * outcome's snapshot is applied to the repository's view. The notice (the outcome's headline and
 * the line under it): `done`, with a button per hint; `failed`, with the hints and a link to its
 * command-log entries, where git's own text is; `stopped` (git stopped on conflicts), none: the
 * conflict banner shows it. A pull that needs to be told whether to merge or rebase (hint
 * `choose_pull_mode`) shows that choice instead of a notice, and is sent again as chosen. An error from the core is reported, and the promise rejects
 * with it; errors with a code in `ownErrors` are not reported: the caller shows them (a
 * dialog shows a refused name beside its field). `confirmWith` lets the dialog that sent the
 * request ask in place of the confirmation (see its type). With `ownRefusals`, a request the core refused in its turn
 * before writing anything (`failed`, no command written, no detail: "there is a worktree there
 * already") is not reported either: the dialog that sent it shows the reason beside its fields.
 */
export async function runOp(
  repoId: number,
  request: OpRequest,
  {
    ownErrors = [],
    ownRefusals = false,
    ownOutcome = false,
    confirmWith,
  }: {
    ownErrors?: CoreErrorDto["code"][];
    ownRefusals?: boolean;
    /** The caller says how it went (a dialog that stays open on a failure): no notice. */
    ownOutcome?: boolean;
    /**
     * Asks the user itself (the dialog that sent the request, inside it) when it returns a
     * promise of the answer; null: the usual confirmation.
     */
    confirmWith?: (outcome: OpOutcome, again: boolean) => Promise<boolean> | null;
  } = {},
): Promise<OpOutcome> {
  let confirmed: Confirmed[] = [];
  for (;;) {
    let outcome: OpOutcome;
    try {
      outcome = await api.runOp(repoId, request, confirmed);
    } catch (e) {
      if (!(e instanceof CoreError && ownErrors.includes(e.code))) reportError(e);
      throw e;
    }
    findRepoView(repoId)?.applySnapshot(outcome.snapshot);
    if (outcome.status !== "needs_confirmation") {
      if (ownOutcome) settle(repoId, outcome);
      else if (!(ownRefusals && isRefusal(outcome))) report(repoId, outcome, request);
      const branch = pushedBranch(request, outcome);
      if (branch !== null) pushListener?.(repoId, branch);
      return outcome;
    }
    const again = confirmed.length > 0;
    const asked = confirmWith?.(outcome, again) ?? confirm(repoId, outcome, again);
    if (!(await asked)) return outcome;
    confirmed = outcome.dangers.map((d) => ({ kind: d.kind, token: d.token }));
  }
}

/** Told of each push the user asked for that went through: the repository, the local branch. */
type PushListener = (repoId: number, branch: string) => void;
let pushListener: PushListener | null = null;

/**
 * Has `listener` told of every push the user asks for that goes through: Push, Commit &
 * Push, a notice's Push or Force push (every push runs through `runOp`; a fetch never
 * pushes, and Create pull request's own push is not one of these).
 */
export function onUserPush(listener: PushListener | null): void {
  pushListener = listener;
}

/**
 * The local branch `request` pushed, when it pushed one and the push went through: a push
 * that is done; a commit with its push that is done and offers no push again (the push did
 * not run when it does). Null otherwise.
 */
export function pushedBranch(request: OpRequest, outcome: OpOutcome): string | null {
  if (outcome.status !== "done") return null;
  if (request.op === "push") return request.branch;
  if (request.op !== "commit" || !request.push) return null;
  if (outcome.hints.some((h) => h.kind === "push" || h.kind === "force_push")) return null;
  const snap = outcome.snapshot;
  const wt = snap.worktrees.find((w) => w.path === request.expectWorktree);
  return wt ? wt.branch : request.expectWorktree === snap.activeWorktree ? snap.head.branch : null;
}

/** Whether `outcome` is a refusal in the request's turn: failed before any command was written. */
export function isRefusal(outcome: OpOutcome): boolean {
  return outcome.status === "failed" && outcome.logFrom === 0 && outcome.detail === null && outcome.hints.length === 0;
}

/** What runs in each repository, for the busy indicator. */
export const ops = {
  /** The operation running in repository `repoId` (with the count queued behind it), or null. */
  busy(repoId: number): RepoSnapshot["op"] {
    return findRepoView(repoId)?.snapshot.op ?? null;
  },
};

/**
 * Shows the dangers of `outcome` (on top of any dialog open) and resolves to whether the
 * user went ahead. Only the first answer counts, and it closes this confirmation only. For
 * a repository other than the active tab's, the confirmation names it. `again`: the user
 * confirmed before, and what it is about has changed since: the confirmation says so.
 */
function confirm(repoId: number, outcome: OpOutcome, again: boolean): Promise<boolean> {
  return new Promise((resolve) => {
    let ended = false;
    const end = (yes: boolean) => {
      if (ended) return;
      ended = true;
      closeDialog(id);
      resolve(yes);
    };
    const repository = repoId === app.activeRepoId ? null : (findRepoView(repoId)?.snapshot.name ?? null);
    const id = openDialog(ConfirmDialog, {
      title: outcome.title,
      dangers: outcome.dangers,
      repository,
      again,
      onConfirm: () => end(true),
      onCancel: () => end(false),
    });
  });
}

/**
 * What every outcome does besides its notice: a stopped operation is marked so for the log,
 * and notices whose buttons may no longer hold go.
 */
function settle(repoId: number, outcome: OpOutcome): void {
  if (outcome.status === "stopped") markStopped(outcome.opId);
  for (const t of app.toasts) {
    if (t.until && t.until.repoId === repoId && outcome.opId > t.until.opId) dismissToast(t.id);
  }
}

/** Operations whose success shows by itself: HEAD moves, the window's branch changes. */
const CHECKOUTS = new Set<OpRequest["op"]>(["checkout_branch", "checkout_remote", "checkout_commit"]);

function report(repoId: number, outcome: OpOutcome, request: OpRequest): void {
  // Where the operation ran: the worktree it was asked for, not whichever is active by the
  // time its outcome arrives (one that names none ran from the active one).
  const ranIn = "expectWorktree" in request ? request.expectWorktree : outcome.snapshot.activeWorktree;
  // What earlier notices offered may no longer hold once a later operation ran there:
  // its snapshot may never have shown it running.
  settle(repoId, outcome);
  const choose = outcome.hints.find((h) => h.kind === "choose_pull_mode");
  if (outcome.status === "failed" && choose) {
    const upstream = findRepoView(repoId)?.loadedLabel(choose.branch)?.upstream ?? null;
    showDialog(PullDialog, {
      repoId,
      branch: choose.branch,
      upstream,
      message: outcome.message,
      head: headOf(repoId),
      worktree: ranIn,
    });
    return;
  }
  // What a notice offers runs where the operation ran: switched away since, it is refused.
  const actions = outcome.hints.flatMap((hint) => hintActions(repoId, hint, ranIn));
  // A failure's git text is in the command log, which the notice links to; folded in the
  // notice only when the log has nothing of it. What a success has to add (git's note on
  // changes it could not put back, a command to run) is folded in the notice.
  const logged = outcome.logFrom > 0;
  const detail = logged && outcome.status === "failed" ? undefined : (outcome.detail ?? undefined);
  // The notice stays: the log is read against it.
  const showLog = (): ToastAction => ({ label: "Show log", keepOpen: true, run: () => showLog_(repoId, outcome.logFrom) });
  const { title: message, note } = outcome.notice;
  // A notice that offers what to do next waits for the user, until the next operation there.
  // One whose only offer is to take it back does not wait: it leaves like any notice with a
  // button (and at the next operation there, when that comes first).
  const until = actions.length > 0 ? { repoId, opId: outcome.opId } : undefined;
  const waits = outcome.hints.some((h) => h.kind !== "undo" && h.kind !== "choose_pull_mode");
  // A Skip applies while git is stopped on the commit it is for.
  const skip = outcome.hints.find((h) => h.kind === "skip");
  const holds = skip ? () => findRepoView(repoId)?.snapshot.inProgress?.commit === skip.commit : undefined;
  // A checkout that went as asked says nothing: the branch at the top of the window and the
  // graph show it. One with something to add (git's output: not fast-forwarded) still does.
  const shownAlready = CHECKOUTS.has(request.op) && actions.length === 0 && !outcome.detail;
  if (outcome.status === "done" && shownAlready) return;
  if (outcome.status === "done") {
    notify({ kind: "success", message, note, detail, foldDetail: true, actions, persistent: waits, until, holds });
  } else if (outcome.status === "failed") {
    notify({
      kind: "error",
      message,
      note,
      detail,
      foldDetail: true,
      persistent: true,
      until,
      holds,
      actions,
      link: logged ? showLog() : undefined,
    });
  }
}

/** Runs a follow-up from a notice's button; its failure is reported by runOp. */
async function followUp(repoId: number, request: OpRequest): Promise<void> {
  try {
    await runOp(repoId, request);
  } catch {
    // Reported already.
  }
}

/** The buttons a hint puts on a notice; `worktree`: where the operation that gave it ran. */
function hintActions(repoId: number, hint: OpHint, worktree: string): ToastAction[] {
  switch (hint.kind) {
    case "push": {
      const { branch, remote } = hint;
      const push: OpRequest = { op: "push", branch, remote, to: null, force: false };
      // The notice names the branch; the button says where it goes.
      return [{ label: `Push to ${shown(remote)}`, run: () => followUp(repoId, push) }];
    }
    case "fetch":
      return [{ label: "Fetch", run: () => findRepoView(repoId)?.fetch() }];
    case "pull": {
      const { branch } = hint;
      // HEAD as shown when the button is pressed: the pull names its branch.
      const pull = (): OpRequest => ({
        op: "pull",
        branch,
        mode: "default",
        expectHead: headOf(repoId),
        expectWorktree: worktree,
      });
      return [{ label: "Pull", run: () => followUp(repoId, pull()) }];
    }
    case "force_push": {
      const { branch, remote, to } = hint;
      const push: OpRequest = { op: "push", branch, remote, to, force: true };
      // Asks first, naming the branch and where it goes; named here too when that is not its
      // namesake.
      const label = to === null || to === branch ? "Force push…" : `Force push to ${shown(`${remote}/${to}`)}…`;
      return [{ label, danger: true, run: () => followUp(repoId, push) }];
    }
    case "choose_pull_mode":
      return []; // a dialog asks instead (see report)
    case "skip":
      return [
        {
          label: "Skip this commit",
          run: () =>
            followUp(repoId, { op: "skip", expectHead: headOf(repoId), commit: hint.commit, expectWorktree: worktree }),
        },
      ];
    case "make_active": {
      const target = hint.worktree;
      return [
        {
          label: "Make that worktree active",
          run: () => {
            api
              .setActiveWorktree(repoId, target)
              .then((snapshot) => findRepoView(repoId)?.applySnapshot(snapshot))
              .catch((e: unknown) => reportError(e, "Could not make that worktree active"));
          },
        },
      ];
    }
    case "open_url": {
      const { url, label } = hint;
      return [{ label, run: () => void openExternal(repoId, { target: "url", url }) }];
    }
    case "undo":
      // Refused by the core when the repository is no longer as the operation left it.
      return [{ label: "Undo", run: () => followUp(repoId, { op: "undo", undo: hint.undo, expectWorktree: worktree }) }];
    case "remove_index_lock":
      // The core asks to confirm, in red, naming the file and its age.
      return [
        {
          label: "Remove the lock file…",
          danger: true,
          run: () => followUp(repoId, { op: "remove_index_lock", expectWorktree: hint.worktree }),
        },
      ];
  }
}

/** HEAD of repository `repoId` as its tab shows it now. */
function headOf(repoId: number): RepoSnapshot["head"] {
  return findRepoView(repoId)?.snapshot.head ?? { branch: null, hash: null };
}
