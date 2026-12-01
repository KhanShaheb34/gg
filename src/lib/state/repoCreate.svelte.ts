// Creating a GitHub repository for the active one, from the app's side: the accounts gh last
// said a repository can be made under (kept for the session, asked again each time the
// dialog opens, shown meanwhile), and opening the dialog from wherever it is offered (the
// Pull request tab, the toolbar's Publish to GitHub…, ⌘⇧↑ with no remote, the Repository menu).

import RepoCreateDialog from "../components/dialogs/RepoCreateDialog.svelte";
import { api } from "../ipc";
import { createRepoReason } from "../repoCreate";
import type { HostOwners } from "../types";
import { toast } from "./app.svelte";
import { overlays, showDialog } from "./overlays.svelte";
import type { RepoView } from "./repo.svelte";

/** The accounts gh last gave, per host (github.com first), and whether they are being asked for. */
export const owners = $state({ hosts: null as HostOwners[] | null, loading: false });

let asking: Promise<void> | null = null;

/** Asks gh for the accounts again (a request while one is out waits for it). */
export function loadOwners(): Promise<void> {
  if (asking) return asking;
  owners.loading = true;
  asking = api
    .repoCreateOwners()
    .then(
      (hosts) => {
        owners.hosts = hosts;
      },
      (e: unknown) => {
        owners.hosts = [
          {
            host: "github.com",
            login: null,
            orgs: [],
            problem: "failed",
            message: e instanceof Error ? e.message : String(e),
            detail: null,
          },
        ];
      },
    )
    .finally(() => {
      owners.loading = false;
      asking = null;
    });
  return asking;
}

/**
 * Opens the Create repository dialog for `view`'s repository (once: a second ask while it is
 * open does nothing). With an `origin` already, it says so instead (`fromKeys`, the keys or the
 * menu: as a notice; a control offering it is disabled with the reason).
 */
export function openRepoCreate(view: RepoView, fromKeys = false): void {
  const why = createRepoReason(view.snapshot);
  if (why) {
    if (fromKeys) toast("info", why, "A GitHub repository is created for one that has none.");
    return;
  }
  if (overlays.dialogs.some((d) => d.component === RepoCreateDialog)) return;
  showDialog(RepoCreateDialog, { view });
}
