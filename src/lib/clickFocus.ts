// A clicked control takes the focus, in every engine.

/**
 * What a click focuses in most engines and not in WebKit on macOS, which leaves the focus
 * where it was (or gives it to the nearest thing around the control that can take it).
 */
const PRESSED =
  'button, a[href], summary, input[type="checkbox"], input[type="radio"], input[type="range"], input[type="button"], input[type="submit"], input[type="reset"]';

/** The parts of an element used, so tests can stand in for one. */
interface El {
  closest(selector: string): El | null;
  matches(selector: string): boolean;
  contains(other: El | null): boolean;
  focus(options?: { preventScroll?: boolean }): void;
  readonly control?: El | null;
}
/** The parts of `document` used. */
interface Doc {
  readonly activeElement: unknown;
  addEventListener(name: string, listener: (e: Event) => void, capture: boolean): void;
  removeEventListener(name: string, listener: (e: Event) => void, capture: boolean): void;
}

/**
 * Gives the focus to a button, link, tick box or choice when it is clicked, where the engine
 * has not: the app counts on it (a dialog gives the focus back to what opened it, the keys go
 * on from what was pressed), and WebKit on macOS does not do it. Nothing changes where the
 * engine does, where the press was told to leave the focus alone (its `pointerdown` or
 * `mousedown` cancelled), or where something else took the focus during the press.
 * Returns a function that stops it.
 */
export function focusClicked(doc: Doc): () => void {
  // The press the next click ends: its events (asked at the click whether one was cancelled,
  // whoever cancelled it and wherever it stopped), and where the focus was before it.
  let press: Event[] = [];
  let before: unknown = null;
  const onDown = (e: Event) => {
    if (e.type === "pointerdown") {
      press = [];
      before = doc.activeElement;
    }
    press.push(e);
  };
  const onClick = (e: Event) => {
    const { detail, button } = e as MouseEvent;
    // From the keyboard (Enter or Space on what has the focus already), or another button.
    if (detail === 0 || button !== 0) return;
    if (press.length === 0 || press.some((p) => p.defaultPrevented)) return;
    const target = e.target as unknown as El | null;
    if (!target || typeof target.closest !== "function") return;
    // A label's click is its control's.
    const el = target.closest(PRESSED) ?? target.closest("label")?.control ?? null;
    if (!el || !el.matches(PRESSED) || el.matches(":disabled")) return;
    const now = doc.activeElement as El | null;
    if (now === el) return;
    // Moved by something else since the press began, onto something that is not around the control.
    if (now !== before && !(now && typeof now.contains === "function" && now.contains(el))) return;
    el.focus({ preventScroll: true });
  };
  doc.addEventListener("pointerdown", onDown, true);
  doc.addEventListener("mousedown", onDown, true);
  doc.addEventListener("click", onClick, true);
  return () => {
    doc.removeEventListener("pointerdown", onDown, true);
    doc.removeEventListener("mousedown", onDown, true);
    doc.removeEventListener("click", onClick, true);
  };
}
