import { describe, expect, it } from "vitest";
import { markKeysInUse } from "./keyFocus";

function fakeDoc() {
  const listeners = new Map<string, (e: Event) => void>();
  const attrs = new Map<string, string>();
  return {
    attrs,
    key: (key: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey", boolean>> = {}) =>
      listeners.get("keydown")?.({ key, metaKey: false, ctrlKey: false, altKey: false, ...mods } as unknown as Event),
    press: () => listeners.get("pointerdown")?.({} as Event),
    count: () => listeners.size,
    documentElement: {
      setAttribute: (name: string, value: string) => void attrs.set(name, value),
      removeAttribute: (name: string) => void attrs.delete(name),
    },
    addEventListener: (name: string, fn: (e: Event) => void) => void listeners.set(name, fn),
    removeEventListener: (name: string) => void listeners.delete(name),
  };
}

describe("markKeysInUse", () => {
  it("marks the page from a key press until the pointer is pressed", () => {
    const doc = fakeDoc();
    markKeysInUse(doc);
    expect(doc.attrs.has("data-keys")).toBe(false);
    doc.key("ArrowDown");
    expect(doc.attrs.has("data-keys")).toBe(true);
    doc.press();
    expect(doc.attrs.has("data-keys")).toBe(false);
  });

  it("does not take a shortcut or a modifier going down for the keyboard in use", () => {
    const doc = fakeDoc();
    markKeysInUse(doc);
    doc.key("k", { metaKey: true });
    doc.key("k", { ctrlKey: true });
    doc.key("Shift");
    doc.key("Meta");
    expect(doc.attrs.has("data-keys")).toBe(false);
  });

  it("stops when told to, the mark taken away", () => {
    const doc = fakeDoc();
    const stop = markKeysInUse(doc);
    doc.key(" ");
    stop();
    expect(doc.attrs.has("data-keys")).toBe(false);
    expect(doc.count()).toBe(0);
  });
});
