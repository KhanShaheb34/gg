// Text pasted into a field that takes a branch name is made into one: "Message posted to
// Zoom" becomes "message-posted-to-zoom", inserted at the cursor (over a selection), after
// whatever was typed. Only what is pasted changes; typed text is left as it is.

/** `text` as a branch name: trimmed, in lower case, each run of spaces (any whitespace) one "-". */
export function branchNameFromPaste(text: string): string {
  return text.trim().toLowerCase().replace(/\s+/g, "-");
}

/** The paste handler of a branch-name field. */
export function pasteBranchName(event: ClipboardEvent) {
  const field = event.currentTarget;
  if (!(field instanceof HTMLInputElement) || field.readOnly || field.disabled) return;
  const pasted = event.clipboardData?.getData("text/plain");
  if (!pasted) return;
  const clean = branchNameFromPaste(pasted);
  if (clean === pasted) return; // the field's own paste
  event.preventDefault();
  if (clean === "") return; // only whitespace: nothing to add
  insertText(field, clean);
}

/** Puts `text` in `field` at its cursor, over its selection, as typing would: undoable, and an `input` event follows. */
function insertText(field: HTMLInputElement, text: string) {
  if (document.activeElement !== field) field.focus();
  // The editing command keeps the field's undo history; where it is refused, the text goes in directly.
  if (document.execCommand("insertText", false, text)) return;
  const start = field.selectionStart ?? field.value.length;
  const end = field.selectionEnd ?? start;
  field.setRangeText(text, start, end, "end");
  field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertFromPaste", data: text }));
}
