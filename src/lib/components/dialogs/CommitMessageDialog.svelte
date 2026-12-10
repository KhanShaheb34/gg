<!--
  Edit a commit's message, or squash a commit into the one before it: both end in one message
  to write. The field starts with the commit's whole message (for a squash, the earlier
  commit's and then this one's), read when the dialog opens; until it is there the field
  waits. The core makes the commits again and says so; it asks first when they are pushed.
-->
<script lang="ts">
  import { api } from "../../ipc";
  import type { HeadInfo } from "../../types";
  import Dialog from "../Dialog.svelte";
  import CommitRef from "./CommitRef.svelte";
  import { closeAndRun } from "./run";

  type Props = {
    repoId: number;
    kind: "edit" | "squash";
    hash: string;
    subject: string;
    /** The commit before it: what a squash folds it into. */
    parent: string | null;
    /** HEAD as the menu showed it: nothing is changed if it has moved. */
    head: HeadInfo;
    /** The active worktree it was opened for: what it asks for runs only there. */
    worktree: string;
    close: () => void;
  };

  let { repoId, kind, hash, subject, parent, head, worktree, close }: Props = $props();

  const uid = Math.random().toString(36).slice(2, 8);
  let message = $state("");
  /** The message as read; null until it is (or if it could not be). */
  let original = $state<string | null>(null);
  let reading = $state(true);
  let readError = $state<string | null>(null);
  let parentSubject = $state<string | null>(null);
  let field = $state<HTMLTextAreaElement>();

  $effect(() => {
    let live = true;
    void (async () => {
      try {
        const own = (await api.commitDetails(repoId, hash)).message.trimEnd();
        let text = own;
        if (kind === "squash" && parent !== null) {
          const before = (await api.commitDetails(repoId, parent)).message.trimEnd();
          parentSubject = before.split("\n", 1)[0];
          text = before === "" ? own : own === "" ? before : `${before}\n\n${own}`;
        }
        if (!live) return;
        original = text;
        // Typed while it was read: the user's text stays.
        if (message === "") message = text;
      } catch (e) {
        if (live) readError = e instanceof Error ? e.message : String(e);
      } finally {
        if (live) {
          reading = false;
          // The whole message selected would be lost to the first key: the caret at its end.
          queueMicrotask(() => field?.setSelectionRange(message.length, message.length));
        }
      }
    })();
    return () => {
      live = false;
    };
  });

  const empty = $derived(message.trim() === "");
  const same = $derived(kind === "edit" && original !== null && message.trimEnd() === original);
  const valid = $derived(!reading && !empty && !same);

  function submit() {
    closeAndRun(
      close,
      repoId,
      kind === "edit"
        ? { op: "edit_message", hash, message, expectHead: head, expectWorktree: worktree }
        : { op: "squash_commit", hash, message, expectHead: head, expectWorktree: worktree },
    );
  }
</script>

<Dialog
  title={kind === "edit" ? "Edit message" : "Squash into the commit before"}
  primary={kind === "edit" ? "Save" : "Squash"}
  {valid}
  onSubmit={submit}
  onCancel={close}
>
  {#if kind === "squash"}
    <p class="dialog-text">These two commits become one, with the changes of both.</p>
    <div class="dialog-target pair">
      {#if parent !== null}<CommitRef hash={parent} subject={parentSubject} />{/if}
      <CommitRef {hash} {subject} />
    </div>
  {:else}
    <div class="dialog-target">
      <span class="dialog-target-label">Of</span>
      <CommitRef {hash} {subject} />
    </div>
  {/if}
  <div class="field">
    <label class="field-label" for="commit-message-{uid}">{kind === "edit" ? "Message" : "Message of the one commit"}</label>
    <textarea
      id="commit-message-{uid}"
      class="text-input message"
      rows="6"
      bind:this={field}
      bind:value={message}
      readonly={reading}
      placeholder={reading ? "Reading the message…" : "Summary, then details after an empty line"}
      spellcheck="true"
      aria-describedby="commit-message-hint-{uid}"
      data-testid="commit-message-field"
    ></textarea>
    <p class="field-hint" class:problem={readError !== null} id="commit-message-hint-{uid}">
      {#if readError !== null}
        The message could not be read: {readError}
      {:else}
        The commits from here to the newest are made again with new hashes. Nothing in your files changes.
      {/if}
    </p>
  </div>
</Dialog>

<style>
  .pair {
    display: grid;
    gap: 4px;
    margin-top: 8px;
  }

  .message {
    min-height: 120px;
    max-height: 320px;
  }
</style>
