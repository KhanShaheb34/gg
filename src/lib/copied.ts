// Copying a hash, a link, a path or a command line: said by a small "Copied" beside what was
// copied, gone after a moment (its result is not otherwise on screen), not by a notice in the
// corner; a notice only when there is nothing to show it beside, or when it failed.

import { toast } from "./state/app.svelte";

const SHOWN_MS = 1200;
let shown: { el: HTMLElement; timer: ReturnType<typeof setTimeout> } | null = null;

/** Says "Copied" just above `near` (below it at the window's top) for a moment; read out too. */
export function flashCopied(near: Element): void {
  if (shown) {
    clearTimeout(shown.timer);
    shown.el.remove();
  }
  const r = near.getBoundingClientRect();
  const el = document.createElement("div");
  el.className = "copied-flash";
  el.setAttribute("role", "status");
  el.dataset.testid = "copied";
  el.textContent = "Copied";
  document.body.append(el);
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const left = Math.max(4, Math.min(window.innerWidth - w - 4, r.left + r.width / 2 - w / 2));
  const top = r.top - h - 4 >= 4 ? r.top - h - 4 : r.bottom + 4;
  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
  shown = { el, timer: setTimeout(() => el.remove(), SHOWN_MS) };
}

/**
 * Copies `text` (the `what`: "hash", "link"…) to the clipboard: "Copied" beside `near` when it
 * is on screen, else a notice; a failure as a notice. True when copied.
 */
export async function copyText(text: string, what: string, near?: Element | null): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    toast("error", `Could not copy the ${what}.`);
    return false;
  }
  if (near?.isConnected) flashCopied(near);
  else toast("info", `Copied the ${what}.`);
  return true;
}
