<!--
  Checking out a branch that is behind its upstream and has nothing of its own: update it to
  the upstream first? "Update and switch" checks it out and brings it up to date; "Switch
  without updating" checks it out as it is; Cancel does neither.
-->
<script lang="ts">
  import { commits, shown } from "../../menus/common";
  import Dialog from "../Dialog.svelte";
  import { closeAndRun } from "./run";

  type Props = {
    repoId: number;
    branch: string;
    /** Its upstream ("origin/staging"). */
    upstream: string;
    /** How many commits it is behind the upstream, as last fetched. */
    behind: number;
    /** The active worktree it was opened for: what it asks for runs only there. */
    worktree: string;
    close: () => void;
  };

  let { repoId, branch, upstream, behind, worktree, close }: Props = $props();

  function checkOut(fastForward: boolean) {
    closeAndRun(close, repoId, { op: "checkout_branch", branch, fastForward, expectWorktree: worktree });
  }
</script>

<Dialog
  title="Update {shown(branch)} before switching to it?"
  primary="Update and switch"
  secondary="Switch without updating"
  onSubmit={() => checkOut(true)}
  onSecondary={() => checkOut(false)}
  onCancel={close}
>
  <p class="dialog-text">{shown(branch)} is {commits(behind)} behind {shown(upstream)}.</p>
</Dialog>
