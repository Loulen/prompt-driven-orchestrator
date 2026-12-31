import { describe, expect, it } from "vitest";
import { conditionPillRect } from "./edgeLabels";
import { edgeTwins, laneShift, parallelRoute, twinPillSpot } from "./edgeTwins";
import type { Point, Rect } from "./orthogonalRouter";

/** Out of a right side, back under both cards, into a left side. */
const BACK: Point[] = [
  { x: 200, y: 20 },
  { x: 240, y: 20 },
  { x: 240, y: 100 },
  { x: -40, y: 100 },
  { x: -40, y: 180 },
  { x: 0, y: 180 },
];

const overlap = (a: Rect, b: Rect) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

describe("edgeTwins", () => {
  it("gives a lane to each edge of one path, and leaves the others alone", () => {
    expect(
      edgeTwins([
        { path: "a>b", pill: "PASS" },
        { path: "a>c", pill: null },
        { path: "a>b", pill: "MAYBE" },
        { path: null, pill: "x" },
        { path: null, pill: "y" },
      ]),
    ).toEqual([{ lane: 0, pills: ["PASS", "MAYBE"] }, null, { lane: 1, pills: ["PASS", "MAYBE"] }, null, null]);
  });
});

describe("laneShift", () => {
  it("keeps the first lane on the router's path and alternates the others around it", () => {
    expect([0, 1, 2].map((lane) => laneShift(lane, 3, 40))).toEqual([0, 14, -14]);
  });

  it("tightens the lanes to what the card side holds", () => {
    expect([1, 2, 3, 4].map((lane) => laneShift(lane, 5, 20))).toEqual([8, -8, 16, -16]);
    expect(laneShift(1, 2, 2)).toBe(0);
  });
});

describe("parallelRoute", () => {
  it("runs beside the route all along, its ends on the same sides", () => {
    const beside = parallelRoute(BACK, 14);
    expect(beside).toEqual([
      { x: 200, y: 34 },
      { x: 226, y: 34 },
      { x: 226, y: 86 },
      { x: -54, y: 86 },
      { x: -54, y: 194 },
      { x: 0, y: 194 },
    ]);
    expect(parallelRoute(beside, -14)).toEqual(BACK);
  });

  it("moves a straight wire sideways", () => {
    const straight = [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 100, y: 0 }];
    expect(parallelRoute(straight, 14)).toEqual([{ x: 0, y: 14 }, { x: 50, y: 14 }, { x: 100, y: 14 }]);
    expect(parallelRoute(straight, 0)).toBe(straight);
  });
});

describe("twinPillSpot", () => {
  it("lays the pills of twins clear of each other", () => {
    for (const route of [BACK, [{ x: 0, y: 0 }, { x: 300, y: 0 }]]) {
      const pills = ["verdict = PASS", "verdict = MAYBE", "else"];
      const shiftOf = (lane: number) => laneShift(lane, pills.length, 25);
      const rects = pills.map((pill, lane) => {
        const { at } = twinPillSpot(parallelRoute(route, shiftOf(lane)), [], pill, [], { lane, pills }, shiftOf);
        return conditionPillRect(at, [], pill);
      });
      expect(overlap(rects[0], rects[1])).toBe(false);
      expect(overlap(rects[1], rects[2])).toBe(false);
      expect(overlap(rects[0], rects[2])).toBe(false);
    }
  });
});
