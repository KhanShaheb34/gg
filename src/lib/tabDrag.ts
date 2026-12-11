// The arithmetic of dragging a tab along the strip: where it would land and how far its
// neighbours step aside. Positions are along the strip's content (scrolled part included).

/** The tabs' places as the drag began, in tab order. */
export interface Slots {
  lefts: readonly number[];
  widths: readonly number[];
  /** The space between neighbouring tabs. */
  gap: number;
}

/** How far the pointer must move before a press on a tab becomes a drag. */
export const DRAG_THRESHOLD = 4;

/** `left` kept so the dragged tab (`from`) stays between the strip's first and last places. */
export function clampLeft(s: Slots, from: number, left: number): number {
  const last = s.lefts.length - 1;
  const max = s.lefts[last] + s.widths[last] - s.widths[from];
  return Math.max(s.lefts[0], Math.min(max, left));
}

/**
 * The place the dragged tab (`from`, drawn with its left edge at `left`) lands on: it passes a
 * neighbour once it covers the neighbour's middle (its right edge going right, its left edge
 * going left), so the strip's ends are reached with the tab held there.
 */
export function dropIndex(s: Slots, from: number, left: number): number {
  const right = left + s.widths[from];
  let index = from;
  for (let j = 0; j < s.lefts.length; j++) {
    const middle = s.lefts[j] + s.widths[j] / 2;
    if (j > from && right > middle) index++;
    if (j < from && left < middle) index--;
  }
  return index;
}

/** How far tab `j` steps aside while the dragged tab (`from`) would land on `target`. */
export function shiftOf(s: Slots, from: number, target: number, j: number): number {
  const step = s.widths[from] + s.gap;
  if (j > from && j <= target) return -step;
  if (j < from && j >= target) return step;
  return 0;
}

/** Where the dragged tab's left edge sits once it has landed on `target`. */
export function landedLeft(s: Slots, from: number, target: number): number {
  if (target > from) return s.lefts[target] + s.widths[target] - s.widths[from];
  return s.lefts[target];
}
