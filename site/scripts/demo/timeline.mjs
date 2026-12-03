// What the capture (capture.spec.ts) and the film (film.html, render.mjs) must agree on.

/** Frames per second of the film. */
export const FPS = 60;

/** The app's window while it is filmed, in CSS pixels, and the device pixels each is captured at. */
export const APP = { w: 1152, h: 620, dpr: 3 };

/** The glide through the graph's history: down `px`, then back, each eased, in seconds. */
export const SCROLL = { px: 390, down: 1.9, up: 1.3 };

/** The film's frame in CSS pixels (drawn at 1.5 device pixels each: 1920 by 1200), and where the window sits in it. */
export const STAGE = { w: 1280, h: 800, dpr: 1.5, x: 64, y: 46 };
