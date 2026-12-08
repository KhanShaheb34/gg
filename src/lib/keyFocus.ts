// Whether the keyboard is what is in use, for the focus ring of a choice.

/** Keys that are held with others and move nothing by themselves. */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock", "Fn", "AltGraph"]);

/** The parts of `document` used, so tests can stand in for it. */
interface Doc {
  readonly documentElement: { setAttribute(name: string, value: string): void; removeAttribute(name: string): void };
  addEventListener(name: string, listener: (e: Event) => void, capture: boolean): void;
  removeEventListener(name: string, listener: (e: Event) => void, capture: boolean): void;
}

/**
 * Marks the page (`data-keys` on its root) from a key press until the pointer is pressed.
 * A choice or tick box draws its ring from it (app.css) as well as from `:focus-visible`,
 * which WebKit does not give one reached with the arrow keys, or ticked with Space, when the
 * focus first came to its group without the keyboard (a dialog opened with the mouse).
 * Returns a function that stops it.
 */
export function markKeysInUse(doc: Doc): () => void {
  const root = doc.documentElement;
  const onKey = (e: Event) => {
    const { key, metaKey, ctrlKey, altKey } = e as KeyboardEvent;
    // A shortcut is not moving the focus about; neither is a modifier going down.
    if (metaKey || ctrlKey || altKey || MODIFIERS.has(key)) return;
    root.setAttribute("data-keys", "");
  };
  const onPointer = () => root.removeAttribute("data-keys");
  doc.addEventListener("keydown", onKey, true);
  doc.addEventListener("pointerdown", onPointer, true);
  return () => {
    doc.removeEventListener("keydown", onKey, true);
    doc.removeEventListener("pointerdown", onPointer, true);
    root.removeAttribute("data-keys");
  };
}
