import { describe, expect, it } from "vitest";
import { nearestZoom, steppedZoom, ZOOM_STEPS } from "./zoom";

describe("the text size's steps", () => {
  it("go up and down one at a time and stop at the ends", () => {
    expect(steppedZoom(1, 1)).toBe(1.1);
    expect(steppedZoom(1, -1)).toBe(0.9);
    expect(steppedZoom(1.1, 1)).toBe(1.25);
    expect(steppedZoom(2, 1)).toBe(2);
    expect(steppedZoom(0.8, -1)).toBe(0.8);
  });

  it("go back to the designed size from anywhere", () => {
    for (const step of ZOOM_STEPS) expect(steppedZoom(step, 0)).toBe(1);
  });

  it("take a size that is no step as the nearest one", () => {
    expect(nearestZoom(1.2)).toBe(1.25);
    expect(nearestZoom(0.1)).toBe(0.8);
    expect(nearestZoom(9)).toBe(2);
    expect(steppedZoom(1.2, 1)).toBe(1.5);
  });

  it("take what is no size as the designed one", () => {
    for (const bad of [Number.NaN, Infinity, "1.5", null, undefined]) expect(nearestZoom(bad)).toBe(1);
  });
});
