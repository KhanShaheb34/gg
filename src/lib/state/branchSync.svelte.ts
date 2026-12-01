// What the toolbar's sync control and ⌘⇧↑ / ⌘⇧↓ (the native menu's Push and Pull) do: the
// current branch's push, pull or Publish (Publish to GitHub with no remote at all), as
// branchSync.ts words them. A click (or the keys)
// sent is held per repository until its outcome, so a second meanwhile sends nothing.

import { branchSync, publishToGitHub } from "../branchSync";
import PushDialog from "../components/dialogs/PushDialog.svelte";
import { toast } from "./app.svelte";
import { runOp } from "./ops.svelte";
import { showDialog } from "./overlays.svelte";
import type { RepoView } from "./repo.svelte";
import { openRepoCreate } from "./repoCreate.svelte";

/** The push or pull sent from the control or the keys, by repository, until its outcome. */
export const syncSending: Record<number, "pull" | "push" | undefined> = $state({});

/**
 * Pushes or pulls the current branch of `view`'s repository as the toolbar's control does:
 * to its upstream in one step, else through the Push dialog (an upstream of another name, or
 * none: Publish). `fromKeys`: asked by the keys or the menu, which say why when nothing can be
 * done (the control shows it).
 */
export async function runSync(view: RepoView, kind: "pull" | "push", fromKeys = false): Promise<void> {
  const snap = view.snapshot;
  const s = branchSync(snap);
  const say = (why: string) => {
    if (fromKeys) toast("info", why.endsWith(".") ? why : `${why}.`);
  };
  if (!s) {
    // No remote at all: a push publishes to GitHub (the Create repository dialog).
    const github = publishToGitHub(snap);
    if (github && kind === "push") {
      if (github.disabledReason) return say(github.disabledReason);
      openRepoCreate(view, fromKeys);
      return;
    }
    say(snap.remotes.length === 0 ? "This repository has no remote" : `There is no branch checked out to ${kind}`);
    return;
  }
  if (syncSending[snap.repoId] !== undefined) return;
  if (s.publish) {
    if (kind === "pull") return say(`${s.branch} has no upstream to pull from: publish it first`);
    if (s.publish.disabledReason) return say(s.publish.disabledReason);
    showDialog(PushDialog, { repoId: snap.repoId, branch: s.branch, upstream: null, remotes: snap.remotes });
    return;
  }
  const part = s[kind];
  if (!part) return say(`${s.branch}'s upstream, ${s.upstream}, is a local branch: there is nothing to push to`);
  if (part.disabledReason) return say(part.disabledReason);
  if (part.request === null) {
    showDialog(PushDialog, { repoId: snap.repoId, branch: s.branch, upstream: s.upstream, remotes: snap.remotes });
    return;
  }
  syncSending[snap.repoId] = kind;
  try {
    await runOp(view.repoId, part.request);
  } catch {
    // Reported by runOp.
  } finally {
    syncSending[snap.repoId] = undefined;
  }
}
