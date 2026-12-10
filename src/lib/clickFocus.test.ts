import { describe, expect, it } from "vitest";
import { focusClicked } from "./clickFocus";

/** A stand-in element. */
type Fake = {
  kind: string;
  parent: Fake | null;
  control: Fake | null;
  focused: number;
  is(selector: string): boolean;
  matches(selector: string): boolean;
  closest(selector: string): Fake | null;
  contains(other: Fake | null): boolean;
  focus(): void;
};

/** One of `kind` (`button`, `div`, `label`…) inside `parent`; disabled, or a label with its control. */
function el(kind: string, parent: Fake | null = null, opts: { disabled?: boolean; control?: Fake } = {}): Fake {
  const self: Fake = {
    kind,
    parent,
    control: opts.control ?? null,
    focused: 0,
    is(selector) {
      if (selector === ":disabled") return opts.disabled === true;
      if (selector === "label") return kind === "label";
      // The controls' selector: the stand-ins name what it lists.
      return ["button", "a[href]", "summary", "checkbox", "radio"].includes(kind);
    },
    matches(selector) {
      return self.is(selector);
    },
    closest(selector) {
      for (let at: Fake | null = self; at; at = at.parent) if (at.is(selector)) return at;
      return null;
    },
    contains(other) {
      for (let at = other; at; at = at.parent) if (at === self) return true;
      return false;
    },
    focus() {
      self.focused++;
      doc.activeElement = self;
    },
  };
  return self;
}

const listeners = new Map<string, (e: Event) => void>();
const doc = {
  activeElement: null as unknown,
  addEventListener: (name: string, fn: (e: Event) => void) => void listeners.set(name, fn),
  removeEventListener: (name: string) => void listeners.delete(name),
};

/** A press and its click on `target`: what the engine focuses meanwhile, and whether the press was cancelled. */
function click(target: unknown, { engineFocuses = null as unknown, cancelled = "", detail = 1, button = 0 } = {}) {
  const down = (type: string) => ({ type, defaultPrevented: cancelled === type }) as unknown as Event;
  listeners.get("pointerdown")?.(down("pointerdown"));
  listeners.get("mousedown")?.(down("mousedown"));
  if (engineFocuses) doc.activeElement = engineFocuses;
  listeners.get("click")?.({ type: "click", target, detail, button } as unknown as Event);
}

function start() {
  listeners.clear();
  doc.activeElement = null;
  return focusClicked(doc);
}

describe("focusClicked", () => {
  it("focuses a clicked button the engine left without the focus, and one clicked on what is inside it", () => {
    start();
    const button = el("button");
    click(el("svg", button));
    expect(doc.activeElement).toBe(button);
    expect(button.focused).toBe(1);
  });

  it("does nothing where the engine focused it", () => {
    start();
    const button = el("button");
    click(button, { engineFocuses: button });
    expect(button.focused).toBe(0);
  });

  it("takes the focus from what is around the control, which WebKit gives it to", () => {
    start();
    const row = el("div");
    const button = el("button", row);
    click(button, { engineFocuses: row });
    expect(doc.activeElement).toBe(button);
  });

  it("leaves the focus where a cancelled press kept it, whichever of the press's events was cancelled", () => {
    start();
    const button = el("button");
    click(button, { cancelled: "mousedown" });
    click(button, { cancelled: "pointerdown" });
    expect(button.focused).toBe(0);
  });

  it("leaves the focus with whatever else took it during the press", () => {
    start();
    const button = el("button");
    click(button, { engineFocuses: el("input") });
    expect(button.focused).toBe(0);
  });

  it("is for controls a click focuses elsewhere: not plain text, not a disabled button, not a click from the keyboard or another button", () => {
    start();
    const text = el("span", el("div"));
    click(text);
    expect(doc.activeElement).toBe(null);
    const off = el("button", null, { disabled: true });
    click(off);
    const button = el("button");
    click(button, { detail: 0 });
    click(button, { button: 2 });
    expect(off.focused + button.focused).toBe(0);
  });

  it("focuses a label's control", () => {
    start();
    const box = el("checkbox");
    click(el("span", el("label", null, { control: box })));
    expect(doc.activeElement).toBe(box);
  });

  it("stops when told to", () => {
    const stop = start();
    stop();
    expect(listeners.size).toBe(0);
  });
});
