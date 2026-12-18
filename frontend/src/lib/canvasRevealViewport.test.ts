/**
 * Framing a tour step's canvas targets together (CORE-609): the union of their
 * boxes, panned into frame, dezoomed only when it cannot fit.
 */
import { describe, expect, it } from "vitest";
import { revealViewport, unionRect } from "./canvasRevealViewport";

const FRAME = { width: 800, height: 600 };
const PADDING = { top: 48, right: 24, bottom: 24, left: 24 };
const MIN_ZOOM = 0.25;

describe("framing the targets of a step", () => {
  it("does not move when the box is already in frame", () => {
    const viewport = { x: 0, y: 0, zoom: 1 };
    expect(revealViewport(viewport, FRAME, { x: 100, y: 100, width: 200, height: 80 }, PADDING, MIN_ZOOM)).toBeNull();
  });

  it("centres a box cut by the right edge, at the same zoom", () => {
    const viewport = { x: 0, y: 0, zoom: 1 };
    const box = { x: 700, y: 100, width: 200, height: 80 };
    const next = revealViewport(viewport, FRAME, box, PADDING, MIN_ZOOM)!;
    expect(next.zoom).toBe(1);
    // The box's centre lands in the middle of the room the padding leaves.
    expect(800 * next.zoom + next.x).toBe(24 + (800 - 48) / 2);
    expect(140 * next.zoom + next.y).toBe(48 + (600 - 72) / 2);
  });

  it("dezooms just enough when the box does not fit, never below the floor", () => {
    const viewport = { x: 0, y: 0, zoom: 1.2 };
    const box = { x: 0, y: 0, width: 1500, height: 100 };
    const next = revealViewport(viewport, FRAME, box, PADDING, MIN_ZOOM)!;
    expect(next.zoom).toBeCloseTo((800 - 48) / 1500);
    const left = box.x * next.zoom + next.x;
    const right = (box.x + box.width) * next.zoom + next.x;
    expect(left).toBeGreaterThanOrEqual(0);
    expect(right).toBeLessThanOrEqual(800 + 1e-9);
    // Fitted to the edge of the room, the box stays clear of the toolbar.
    const bigTall = revealViewport(viewport, FRAME, { x: 0, y: 0, width: 100, height: 1000 }, PADDING, MIN_ZOOM)!;
    expect(0 * bigTall.zoom + bigTall.y).toBeCloseTo(48);
    expect(1000 * bigTall.zoom + bigTall.y).toBeCloseTo(600 - 24);

    const huge = revealViewport(viewport, FRAME, { x: 0, y: 0, width: 100_000, height: 100 }, PADDING, MIN_ZOOM)!;
    expect(huge.zoom).toBe(MIN_ZOOM);
  });

  it("never magnifies", () => {
    const viewport = { x: -5000, y: 0, zoom: 0.5 };
    const next = revealViewport(viewport, FRAME, { x: 0, y: 0, width: 50, height: 50 }, PADDING, MIN_ZOOM)!;
    expect(next.zoom).toBe(0.5);
  });
});

describe("the union of the targets", () => {
  it("covers every box, and is null for none", () => {
    expect(unionRect([])).toBeNull();
    expect(
      unionRect([
        { x: 10, y: 20, width: 100, height: 50 },
        { x: 300, y: -10, width: 40, height: 40 },
      ]),
    ).toEqual({ x: 10, y: -10, width: 330, height: 80 });
  });
});
