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

/** How far the pill is from a wire; 0 when it touches it. */
const toWire = (box: Rect, wire: Point[]) =>
  Math.min(
    ...wire.slice(1).map((b, i) => {
      const a = wire[i];
      const dx = Math.max(Math.min(a.x, b.x) - box.x - box.width, box.x - Math.max(a.x, b.x), 0);
      const dy = Math.max(Math.min(a.y, b.y) - box.y - box.height, box.y - Math.max(a.y, b.y), 0);
      return Math.hypot(dx, dy);
    }),
  );

/** The pill of each lane of `route`, placed as the canvas does. */
function placed(route: Point[], pills: string[], cards: Rect[] = [], taken: Rect[] = []) {
  const lanes = pills.map((_, lane) => parallelRoute(route, laneShift(lane, pills.length, 38)));
  const boxes = pills.map((pill, lane) =>
    conditionPillRect(twinPillSpot(lanes, { lane, pills }, cards, pill, taken).at, cards, pill),
  );
  return { lanes, boxes };
}

function expectEachOnItsOwnWire({ lanes, boxes }: ReturnType<typeof placed>) {
  boxes.forEach((box, lane) => {
    lanes.forEach((wire, other) => {
      if (other === lane) return;
      expect(toWire(box, wire)).toBeGreaterThan(toWire(box, lanes[lane]));
      expect(overlap(box, boxes[other])).toBe(false);
    });
  });
}

describe("twinPillSpot", () => {
  const STRAIGHT = [{ x: 0, y: 0 }, { x: 300, y: 0 }];
  const DOWN = [{ x: 0, y: 0 }, { x: 0, y: 200 }];
  const ELBOW = [{ x: 0, y: 0 }, { x: 200, y: 0 }, { x: 200, y: 200 }];
  // Two cards one under the other, as the default layout stacks them.
  const STACKED: Rect[] = [{ x: 0, y: -18, width: 250, height: 76 }, { x: 0, y: 150, width: 250, height: 76 }];
  const AROUND = [
    { x: 250, y: 20 },
    { x: 300, y: 20 },
    { x: 300, y: 104 },
    { x: -36, y: 104 },
    { x: -36, y: 188 },
    { x: 0, y: 188 },
  ];

  it.each([
    ["straight across", STRAIGHT, []],
    ["straight back", [...STRAIGHT].reverse(), []],
    ["straight down", DOWN, []],
    ["round a corner", ELBOW, []],
    ["back under both cards", BACK, []],
    ["between stacked cards", AROUND, STACKED],
  ])("lays each of two pills nearer its own wire than its twin's: %s", (_, route, cards) => {
    const pair = placed(route, ["verdict = PASS", "verdict = FAIL"], cards);
    expectEachOnItsOwnWire(pair);
    for (const box of pair.boxes) for (const card of cards) expect(overlap(box, card)).toBe(false);
  });

  it.each([
    ["straight across", STRAIGHT],
    ["round a corner", ELBOW],
    ["back under both cards", BACK],
  ])("sets the pill of a wire that runs between two others on that wire: %s", (_, route) => {
    const three = placed(route, ["verdict = PASS", "verdict = MAYBE", "else"]);
    expectEachOnItsOwnWire(three);
    expect(toWire(three.boxes[0], three.lanes[0])).toBe(0);
  });

  it("keeps along the wire, not past a bend where other edges run", () => {
    // Cards of a Run, closer together: the lower wire runs right over the second card.
    const cards: Rect[] = [{ x: 0, y: -10, width: 250, height: 58 }, { x: 0, y: 139, width: 250, height: 58 }];
    const tight = [
      { x: 250, y: 18 },
      { x: 300, y: 18 },
      { x: 300, y: 122 },
      { x: -36, y: 122 },
      { x: -36, y: 168 },
      { x: 0, y: 168 },
    ];
    for (const pills of [["verdict = PASS", "verdict = FAIL"], ["verdict = PASS", "verdict = FAIL", "verdict = MAYBE"]]) {
      const { lanes, boxes } = placed(tight, pills, cards);
      expectEachOnItsOwnWire({ lanes, boxes });
      expect(boxes[0]).toMatchObject({ y: 114 });
      boxes.forEach((box, lane) => {
        const besideTheBend = box.x < lanes[lane][2].x && box.x + box.width > lanes[lane][2].x;
        expect(besideTheBend).toBe(false);
      });
    }
  });

  it("leaves the middle of a segment free, where its drag handle is", () => {
    const { boxes } = placed(BACK, ["verdict = PASS", "verdict = MAYBE", "else"]);
    const box = boxes[0];
    expect(box.x < 100 && 100 < box.x + box.width).toBe(false);
  });

  it("keeps clear of a pill placed by hand, still on its own side", () => {
    const pinned: Rect = { x: 60, y: -40, width: 100, height: 40 };
    const pair = placed(STRAIGHT, ["PASS", "FAIL"], [], [pinned]);
    expectEachOnItsOwnWire(pair);
    for (const box of pair.boxes) expect(overlap(box, pinned)).toBe(false);
  });

  it("settles for its own wire where no spot is clear", () => {
    const three = placed(DOWN, ["verdict = PASS", "verdict = MAYBE", "else"]);
    expect(overlap(three.boxes[0], three.boxes[1])).toBe(false);
    expect(three.boxes[0].x + three.boxes[0].width / 2).toBe(0);
  });
});
