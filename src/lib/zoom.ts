// The window's text size: the whole interface drawn larger or smaller, as a browser's zoom
// does (⌘+, ⌘− and ⌘0). Kept for this computer in localStorage, like the graph's column
// widths, and put back when the app starts. The app's window zooms its webview; in a browser
// (the development server's page) the browser's own zoom does it, and nothing here runs.

import { isTauri } from "./platform";

/** The sizes it steps through; 1 is the size the app is designed at. */
export const ZOOM_STEPS = [0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2] as const;
const STORAGE_KEY = "gg.zoom";

/** The step nearest `value` (1 for anything that is no size). */
export function nearestZoom(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return 1;
  return ZOOM_STEPS.reduce((best, step) => (Math.abs(step - value) < Math.abs(best - value) ? step : best), 1);
}

/** The size one step up (`delta` 1) or down (-1) from `current`, or the designed size (0); the ends stay. */
export function steppedZoom(current: number, delta: 1 | -1 | 0): number {
  if (delta === 0) return 1;
  const at = ZOOM_STEPS.indexOf(nearestZoom(current) as (typeof ZOOM_STEPS)[number]);
  return ZOOM_STEPS[Math.min(ZOOM_STEPS.length - 1, Math.max(0, at + delta))];
}

/** The size kept from last time (1 when none is, or it cannot be read). */
export function storedZoom(): number {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    return raw === null ? 1 : nearestZoom(Number(raw));
  } catch {
    return 1;
  }
}

let current = 1;

async function apply(factor: number): Promise<boolean> {
  try {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    await getCurrentWebview().setZoom(factor);
    return true;
  } catch (e) {
    console.error("could not change the text size", e);
    return false;
  }
}

/** Puts the kept size back, when the app starts. */
export async function restoreZoom(): Promise<void> {
  if (!isTauri()) return;
  const kept = storedZoom();
  if (kept !== 1 && (await apply(kept))) current = kept;
}

/**
 * One step larger (`delta` 1) or smaller (-1), or back to the designed size (0), kept for next
 * time. Resolves to the size now, as a percentage, or null when nothing changed (already at
 * that end, or it could not be set).
 */
export async function changeZoom(delta: 1 | -1 | 0): Promise<number | null> {
  if (!isTauri()) return null;
  const next = steppedZoom(current, delta);
  if (next === current || !(await apply(next))) return null;
  current = next;
  try {
    if (next === 1) localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, String(next));
  } catch {
    // Not kept: it holds until the app quits.
  }
  return Math.round(next * 100);
}
