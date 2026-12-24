/**
 * Yjs and d3 keep the clock they find when they load: import this first, and they read the fake
 * one of a test too (the half second within which two changes are one step of Undo, the move of
 * the canvas towards a card).
 */
const real = { date: Date.now, time: performance.now.bind(performance), frame: globalThis.requestAnimationFrame };
const clock = performance;
const date = (): number => (globalThis.Date.now === date ? real.date() : globalThis.Date.now());
const time = (): number => (globalThis.performance === clock ? real.time() : globalThis.performance.now());
const frame = (then: FrameRequestCallback): number => (globalThis.requestAnimationFrame === frame ? real.frame(then) : globalThis.requestAnimationFrame(then));
Date.now = date;
performance.now = time;
globalThis.requestAnimationFrame = frame;
