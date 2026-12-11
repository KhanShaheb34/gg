import { describe, expect, it } from "vitest";
import { clampLeft, dropIndex, landedLeft, shiftOf, type Slots } from "./tabDrag";

// Three tabs of 100, 60 and 120 px with 2 px between: at 0, 102 and 164.
const s: Slots = { lefts: [0, 102, 164], widths: [100, 60, 120], gap: 2 };

describe("dropIndex", () => {
  it("stays put until the tab's middle passes a neighbour's middle", () => {
    expect(dropIndex(s, 0, 0)).toBe(0);
    // Middle of tab 1 is 132; tab 0's middle (left + 50) passes it past left 82.
    expect(dropIndex(s, 0, 81)).toBe(0);
    expect(dropIndex(s, 0, 83)).toBe(1);
    // Middle of tab 2 is 224: past left 174.
    expect(dropIndex(s, 0, 175)).toBe(2);
  });

  it("works leftwards too", () => {
    // Tab 2 (middle at left + 60) passes tab 1's middle (132) below left 72, tab 0's (50) below -10.
    expect(dropIndex(s, 2, 164)).toBe(2);
    expect(dropIndex(s, 2, 71)).toBe(1);
    expect(dropIndex(s, 2, -11)).toBe(0);
  });
});

describe("shiftOf", () => {
  it("steps the tabs passed aside by the dragged tab's width and the gap, the others not", () => {
    // Tab 0 dragged to the end: tabs 1 and 2 step left by 102.
    expect([0, 1, 2].map((j) => shiftOf(s, 0, 2, j))).toEqual([0, -102, -102]);
    // Tab 2 dragged to the start: tabs 0 and 1 step right by 122.
    expect([0, 1, 2].map((j) => shiftOf(s, 2, 0, j))).toEqual([122, 122, 0]);
    expect([0, 1, 2].map((j) => shiftOf(s, 1, 1, j))).toEqual([0, 0, 0]);
  });
});

describe("landedLeft", () => {
  it("is where the tab sits once the others have closed up around it", () => {
    // Tab 0 at the end: its right edge where tab 2's was.
    expect(landedLeft(s, 0, 2)).toBe(184);
    expect(landedLeft(s, 2, 0)).toBe(0);
    expect(landedLeft(s, 1, 1)).toBe(102);
  });
});

describe("clampLeft", () => {
  it("keeps the tab between the strip's first and last places", () => {
    expect(clampLeft(s, 1, -40)).toBe(0);
    expect(clampLeft(s, 1, 500)).toBe(224);
    expect(clampLeft(s, 1, 50)).toBe(50);
  });
});
