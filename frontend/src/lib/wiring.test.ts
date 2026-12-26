import { expect, it } from "vitest";
import type { PortSide } from "../shared/generated/PortSide";
import { AS_IS, box, faults, line, poly, TURNS } from "../test/polyline";
import { table } from "../test/table";
import { approachPoint, enforcePerpendicularEnds, landingLeg } from "./anchorLanding";
import {
  ANCHOR_SIDES, anchorFromPoint, anchorHandleId, anchorPoint, anchorsByDropOnBody, chooseAnchorSide, dropAnchor, handlePin,
  isEmergentInputNode, landsByDrop, outwardDelta, rimHandleId, sideFromAnchorHandle, sideFromRimHandle,
} from "./anchorSide";
import { drawnEdgeLayout } from "./drawnEdge";
import { autoEdgeRoute } from "./edgeAutoRoute";
import {
  arrowChevron, pathMidpoint, pathPointAt, pathToSvg, roundedPathToSvg, segHandleStyle, segmentHandles,
} from "./edgePath";
import { routeOrthogonal } from "./orthogonalRouter";
import { clipOutside, dragSegmentKeepingRun, dropSpurs, squareUp, storableWaypoints } from "./polylineCleanup";
import { rimBand, rimDepth } from "./rimBand";
import {
  advanceGesture, droppedPath, gesturePath, hoverLanding, landingAt, startGesture, type HoveredHandle, type HoveredNode,
} from "./wiringGesture";
import {
  crispOffset, DEFAULT_GRID_SIZE, dragSegmentOnGrid, GRID_SIZES, gridStep, isGridSize, mergeAlignedSegments, resolveGridSize,
  snapBadgeText, snapPolyline, snapStepAtZoom, snapToGrid,
} from "./wiringGrid";
import { pendingSource, resetWiringSession, wiringGesture, wiringTrace } from "./wiringSession";

const at = (text: string) => poly(text)[0];
const O = { x: 0, y: 0 };
const length = (points: ReturnType<typeof poly>) => points.slice(1).reduce((sum, b, i) => sum + Math.abs(b.x - points[i].x) + Math.abs(b.y - points[i].y), 0);

it("the wiring grid has three steps, the pipeline's own wins, and a dezoomed gesture snaps to a multiple of it", () => {
  expect(GRID_SIZES.map((size) => [size, gridStep(size)])).toEqual([["S", 20], ["M", 30], ["L", 40]]);
  expect(DEFAULT_GRID_SIZE).toBe("M");
  table(
    {
      "the pipeline's own": [["S", "L"], "S"],
      "none, the reader's": [[null, "L"], "L"],
      "absent, the reader's": [[undefined, "S"], "S"],
      "a hand-edited one the app does not know": [["XL", "M"], "M"],
    } as const,
    ([own, reader]) => resolveGridSize(own, reader),
  );
  expect(["S", "M", "L", "XL", "s", null, 30].map(isGridSize)).toEqual([true, true, true, false, false, false, false]);
  table(
    {
      "to the nearest line": [["97,61", "0,0", 30], "90,60"],
      "negative": [["97,-13", "0,0", 40], "80,0"],
      "already on it": [["200,-120", "0,0", 40], "200,-120"],
      "through an origin off the lattice": [["60,50", "13,7", 40], "53,47"],
      "on that origin": [["14,8", "13,7", 40], "13,7"],
    } as const,
    ([p, origin, step]) => line([snapToGrid(at(p), at(origin), step)]).replaceAll("-0", "0"),
  );
  table(
    {
      "a cell of 30px": [[30, 1], "snap ×1"],
      "exactly 16px is enough": [[20, 0.8], "snap ×1"],
      "zoomed in, never a half step": [[20, 4], "snap ×1"],
      "15px is short": [[30, 0.5], "snap ×2 · 60px"],
      "twice is still short": [[30, 0.25], "snap ×4 · 120px"],
      "far away": [[30, 0.1], "snap ×8 · 240px"],
      "no zoom": [[30, 0], "snap ×1"],
      "a broken zoom": [[30, NaN], "snap ×1"],
    } as const,
    ([step, zoom]) => {
      const snap = snapStepAtZoom(step, zoom);
      expect(snap.step).toBe(step * snap.factor);
      return snapBadgeText(snap.factor, snap.step);
    },
  );
  table({ "half a pixel": [[0, 10.5, 1], 0.5], whole: [[0, 10, 1], 0], "zoomed out": [[30, 0.25, 0.5], -0.5] } as const, ([flow, shift, zoom]) =>
    crispOffset(flow, shift, zoom),
  );
});

it("the band a wire is pulled from is 8px on screen at any zoom, at most 3px of it and a quarter of the card inside", () => {
  const card = { width: 160, height: 36 };
  expect(ANCHOR_SIDES.map((side) => rimDepth(side, card))).toEqual([160, 160, 36, 36]);
  table(
    {
      "100 %": [[1, 36], [8, 3, 5]],
      "200 %": [[2, 36], [4, 1.5, 2.5]],
      "25 %, 3px would be a third of the card": [[0.25, 36], [32, 9, 23]],
      "no zoom": [[0, 36], [8, 3, 5]],
      "no depth": [[1, -4], [8, 0, 8]],
    } as const,
    ([zoom, depth]) => Object.values(rimBand(zoom, depth)),
  );
});

// Each frame of a gesture: a cursor, « ^ » with Shift held, « ! » over the target.
function drag(from: string, side: PortSide | null, frames: string, { step = 40, snap = step }: { step?: number; snap?: number } = {}) {
  let gesture = startGesture(at(from), side, step);
  const seen = [line(gesturePath(gesture, null, step))];
  for (const frame of frames.split(" ").filter(Boolean)) {
    gesture = advanceGesture(gesture, {
      cursor: at(frame.replace(/[!^]/, "")), shift: frame.startsWith("^"), overTarget: frame.startsWith("!"), step: snap,
    });
    seen.push(line(gesturePath(gesture, null, step)));
  }
  return { gesture, seen };
}

it("a wire being drawn grows one bend per cell, comes back on itself, and follows the pointer off the grid under Shift", () => {
  table<{ seen: string[] }, string[]>(
    {
      "cell by cell, a corner each time the pointer leaves the line": [
        drag("80,80", "bottom", "85,200 90,280 210,285 210,400 290,480 210,480 210,285 80,280"),
        [
          "80,80 80,120",
          "80,80 80,200",
          "80,80 80,280",
          "80,80 80,280 200,280",
          "80,80 80,280 200,280 200,400",
          "80,80 80,280 200,280 200,480 280,480",
          "80,80 80,280 200,280 200,480",
          "80,80 80,280 200,280",
          "80,80 80,280",
        ],
      ],
      "still in the same cell": [drag("80,80", "bottom", "85,125"), ["80,80 80,120", "80,80 80,120"]],
      "back over its own card": [drag("80,80", "bottom", "80,0"), ["80,80 80,120", "80,80 80,0"]],
      "from no side, straight then a turn": [drag("80,80", null, "200,160"), ["80,80", "80,80 200,80 200,160"]],
      "from no side, straight on, then a turn": [drag("80,80", null, "200,80 200,200"), ["80,80", "80,80 200,80", "80,80 200,80 200,200"]],
      "out of each side": [
        { seen: ANCHOR_SIDES.map((side) => drag("80,80", side, "").seen[0]) },
        ["80,80 40,80", "80,80 120,80", "80,80 80,40", "80,80 80,120"],
      ],
      "a dezoomed canvas snaps on more, the leg stays one step": [
        drag("80,80", "bottom", "100,300", { step: 30, snap: 120 }),
        ["80,80 80,110", "80,80 80,320"],
      ],
      "Shift commits nothing, its release keeps the free run and moves the grid onto its tip": [
        drag("80,80", "bottom", "80,280 ^213,357 ^150,300 ^80,390 ^213,357 213,357 400,500"),
        [
          "80,80 80,120",
          "80,80 80,280",
          "80,80 80,357 213,357",
          "80,80 80,300 150,300",
          "80,80 80,390",
          "80,80 80,357 213,357",
          "80,80 80,357 213,357",
          "80,80 80,357 413,357 413,517",
        ],
      ],
      "Shift at once goes on straight out of its side": [
        { seen: ANCHOR_SIDES.map((side) => drag("80,80", side, "^200,150").seen[1]) },
        ["80,80 200,80 200,150", "80,80 200,80 200,150", "80,80 80,150 200,150", "80,80 80,150 200,150"],
      ],
      "Shift after a turn goes on the way the wire was going": [
        drag("80,80", "bottom", "80,280 200,280 ^300,350"),
        ["80,80 80,120", "80,80 80,280", "80,80 80,280 200,280", "80,80 80,280 300,280 300,350"],
      ],
      "over a target nothing is added, and it comes back": [
        drag("80,80", "bottom", "80,280 !470,420 200,280"),
        ["80,80 80,120", "80,80 80,280", "80,80 80,280", "80,80 80,280 200,280"],
      ],
    },
    ({ seen }) => seen,
  );
});

const CARD = box("400,400 200x80");
const node = (nodeType?: string, id = "target"): HoveredNode => ({
  id, measured: { width: 200, height: 80 }, internals: { positionAbsolute: { x: 400, y: 400 } }, data: nodeType ? { nodeType } : undefined,
});
const handle = (position: string): HoveredHandle => ({ x: 500.4, y: 440, width: 200, height: 80, position });

it("a wire lands on the border it is aimed at, or on a target's own handle, around the card, and never on its own card", () => {
  const { gesture } = drag("80,80", "bottom", "80,280 470,285");
  const late = drag("80,80", "bottom", "80,280 470,285 470,405").gesture;
  const beyond = drag("80,80", "bottom", "80,280 720,280 720,440").gesture;
  const below = drag("80,80", "bottom", "80,560 500,560 500,470").gesture;
  const landed = (g: typeof gesture, drop: string, target: HoveredNode | null, on: HoveredHandle | null = null) =>
    line(droppedPath(g, at(drop), target, on, "source", 40));
  table(
    {
      "on top, reached head-on": [landed(gesture, "470,412", node("agent")), "80,80 80,280 480,280 480,360 470,360 470,400"],
      "the pointer was already on the border": [landed(late, "470,412", node("agent")), "80,80 80,280 480,280 480,360 470,360 470,400"],
      "underneath, around the nearer side": [landed(gesture, "470,470", node("agent")), "80,80 80,280 360,280 360,520 470,520 470,480"],
      "on the right": [landed(gesture, "590,450", node("script")), "80,80 80,280 640,280 640,450 600,450"],
      "on the left, no stub past the turn": [landed(gesture, "408,450", node("end")), "80,80 80,280 360,280 360,450 400,450"],
      "on the left, from the other side of the card": [
        landed(beyond, "408,450", node("agent")), "80,80 80,280 720,280 720,360 360,360 360,450 400,450",
      ],
      "on the left, the last cell traced past the turn is taken back": [landed(drag("280,560", null, "400,560").gesture, "405,440", node("agent")), "280,560 360,560 360,440 400,440"],
      "on a handle, wherever it was dropped": [
        landed(below, "500,470", node("start"), handle("top")),
        "80,80 80,560 640,560 640,360 500,360 500,400",
      ],
      "on nothing": [landed(gesture, "480,320", null), "80,80 80,280 480,280 480,320"],
      "on its own card": [landed(gesture, "480,320", node("agent", "source")), "80,80 80,280 480,280 480,320"],
    },
    (path) => {
      expect(faults(poly(path), { target: CARD })).toEqual([]);
      return path;
    },
  );
  const landing = (drop: string, target: HoveredNode | null, on: HoveredHandle | null = null) => {
    const found = hoverLanding(at(drop), target, on, "source");
    return found && `${found.anchor.side}+${found.anchor.offset} ${line([found.point])}`;
  };
  table(
    {
      "aimed at the left": [landing("408,450", node("agent")), "left+50 400,450"],
      "a handle at the bottom": [landing("408,450", node("start"), handle("bottom")), "bottom+100 500,480"],
      "a handle on no side reads as the left": [landing("408,450", node("start"), handle("middle")), "left+40 400,440"],
      "no handle: the middle of the left": [landing("590,450", node("start")), "left+40 400,440"],
      "a card of no known type": [landing("590,450", node()), "left+40 400,440"],
      "a card not measured yet": [landing("408,450", { ...node("agent"), measured: undefined }), null],
      "nothing": [landing("408,450", null), null],
    },
    (seen) => seen,
  );
  expect(landingAt(at("470,470"), CARD, { side: "top", point: at("500,400") })).toEqual({
    rect: CARD, anchor: { side: "top", offset: 100 }, point: at("500,400"),
  });
});

it("an anchor: the side a drop aims at from the middle of the card, its place along it, clear of the corners", () => {
  const card = box("100,100 200x80");
  const wide = box("0,0 160x35");
  table(
    {
      "left of the card": [[card, "90,140"], "left+40"],
      "right of it": [[card, "310,140"], "right+40"],
      "above": [[card, "150,92"], "top+50"],
      "below": [[card, "150,188"], "bottom+50"],
      "inside, near the right": [[card, "295,150"], "right+50"],
      "the very middle": [[card, "200,140"], "left+40"],
      "a wide card, closer to its top than its left": [[wide, "30,12"], "left+12"],
      "a wide card, closer to its bottom than its right": [[wide, "130,23"], "right+23"],
      "a wide card, its top": [[wide, "80,2"], "top+80"],
      "a wide card, its bottom": [[wide, "80,33"], "bottom+80"],
      "on a corner": [[card, "101,100"], "top+10"],
      "a card with no size": [[box("0,0 0x0"), "5,5"], "left+0"],
    } as const,
    ([rect, drop]) => {
      const anchor = dropAnchor(at(drop), rect);
      expect(anchor.side).toBe(chooseAnchorSide(at(drop), rect));
      return `${anchor.side}+${anchor.offset}`;
    },
  );
  table(
    {
      "a departure sits on the grid": [["173,400", "bottom", 40], "bottom+60 160,180"],
      "a landing is taken to the pixel": [["173,400", "bottom", 0], "bottom+73 173,180"],
      "up the left, to the pixel": [["0,137", "left", 0], "left+37 100,137"],
      "up the right, on the grid": [["0,137", "right", 40], "right+20 300,120"],
      "past the end of the top": [["900,0", "top", 0], "top+190 290,100"],
    } as const,
    ([point, side, step]) => {
      const anchor = anchorFromPoint(at(point), card, side, step);
      return `${anchor.side}+${anchor.offset} ${line([anchorPoint(card, anchor, "left")])}`;
    },
  );
  const sides = (rule: (side: PortSide) => unknown) => Object.fromEntries(ANCHOR_SIDES.map((side) => [side, rule(side)]));
  expect(sides((side) => line([anchorPoint(card, null, side)]))).toEqual({ left: "100,140", right: "300,140", top: "200,100", bottom: "200,180" });
  expect(sides((side) => line([anchorPoint(card, { side } as never, "left")]))).toEqual(sides((side) => line([anchorPoint(card, null, side)])));
  expect(line([anchorPoint(box("0,0 8x40"), { side: "top", offset: 0 }, "top")])).toBe("4,0");
  expect(sides((side) => line([handlePin(at("200,140"), card, side)]))).toEqual(sides((side) => line([anchorPoint(card, null, side)])));
  expect(sides((side) => line([approachPoint(at("200,140"), side, 40)]))).toEqual({ left: "160,140", right: "240,140", top: "200,100", bottom: "200,180" });
  expect(sides((side) => line([outwardDelta(side)]))).toEqual({ left: "-1,0", right: "1,0", top: "0,-1", bottom: "0,1" });
  expect([40, 20, 8].map(landingLeg)).toEqual([40, 20, 16]);

  // The handles a card carries: what they encode, and what is not one.
  expect(ANCHOR_SIDES.map((side) => [sideFromAnchorHandle(anchorHandleId(side)), sideFromRimHandle(rimHandleId(side))])).toEqual(
    ANCHOR_SIDES.map((side) => [side, side]),
  );
  for (const id of ["result", "", null, undefined, "__anchor:middle", "rim-middle"]) {
    expect([id, sideFromAnchorHandle(id), sideFromRimHandle(id), anchorsByDropOnBody(id)]).toEqual([id, null, null, false]);
  }
  expect([sideFromRimHandle("__anchor:left"), sideFromAnchorHandle("rim-left"), anchorsByDropOnBody("__anchor:top")]).toEqual([null, null, true]);
  table(
    { agent: ["agent", [true, true]], script: ["script", [true, true]], end: ["end", [false, true]], start: ["start", [false, false]] } as const,
    (type) => [isEmergentInputNode(type), landsByDrop(type)],
  );
});

type Enforce = { route: string; from?: PortSide; to?: PortSide; leg?: number; target?: string; source?: string; auto?: boolean };
const enforce = ({ from = "bottom", to = "left", leg = 40, target, source, auto }: Enforce, route: string) =>
  line(
    enforcePerpendicularEnds(poly(route), from, to, leg, target ? box(target) : undefined, {
      manual: !auto, sourceRect: source ? box(source) : undefined,
    }),
  );

it("a stored route keeps a straight leg out of its source and into its target, around both cards, and reads back the same", () => {
  const reap = "121,40 160x36";
  const charlie = "121,481 160x35";
  const implementer = "1109,-19 160x35";
  const column = { from: "right", to: "left", source: "200,100 160x36", target: "200,250 160x36", auto: true } as const;
  const close = { from: "bottom", to: "top", leg: 30, source: "327,385 208x65", target: "330,476 55x24" } as const;
  table<Enforce, string>(
    {
      "a corner added before the landing": [
        { route: "160,180 160,400 320,400 500,300" }, "160,180 160,220 160,400 460,400 460,300 500,300",
      ],
      "a waypoint left on the departure point": [
        { route: "160,180 160,180 160,400 500,300" }, "160,180 160,220 160,400 460,400 460,300 500,300",
      ],
      "nothing between the two cards": [{ route: "160,180 300,300" }, "160,180 160,220 160,300 260,300 300,300"],
      "a target behind the departure: turns before it runs back": [
        { route: "160,180 0,300", from: "right", to: "right" }, "160,180 200,180 200,300 40,300 0,300",
      ],
      "a target card in the way: around its corner": [
        { route: "200,-45 160,-45 160,58 121,58", target: reap }, "200,-45 200,-5 81,-5 81,58 121,58",
      ],
      "a route already clear of it": [
        { route: "200,-45 200,0 60,0 60,58 121,58", target: reap }, "200,-45 200,-5 200,0 60,0 60,58 81,58 121,58",
      ],
      "turns after the user's last pin": [
        { route: "240,195 240,300 240,400 121,498", target: charlie }, "240,195 240,235 240,400 81,400 81,498 121,498",
      ],
      "a run dragged under the card stays there, a lane and a half out": [
        { route: "240,195 240,540 81,540 121,498", target: charlie },
        "240,195 240,235 341,235 341,540 81,540 81,498 121,498",
      ],
      "round the far side when the near one would lose that run": [
        { route: "160,195 160,540 81,540 121,498", target: charlie },
        "160,195 160,235 341,235 341,540 81,540 81,498 121,498",
      ],
      "an automatic route turns from its last real corner": [
        { route: "1232,406 1160,406 1160,-1 1110,-1", target: implementer, auto: true },
        "1232,406 1232,446 1070,446 1070,-1 1110,-1",
      ],
      "an automatic route goes under its target": [
        { route: "1232,406 1000,406 1000,417 749,417", target: "748,399 160x35", auto: true },
        "1232,406 1232,446 1000,446 1000,474 709,474 709,417 749,417",
      ],
      "an automatic route goes around the card it leaves, by the shorter way": [
        { route: "360,118 280,118 280,268 200,268", ...column }, "360,118 400,118 400,196 160,196 160,268 200,268",
      ],
      "two close cards share the gap, and a waypoint left inside one is dropped": [
        { route: "400,450 400,436 375,476", ...close }, "400,450 400,463 375,463 375,476",
      ],
      "two close cards in line: straight": [
        { route: "400,330 400,345 400,385", ...close, source: "327,265 208x65", target: "327,385 208x65" }, "400,330 400,357.5 400,385",
      ],
      "close from below": [{ route: "400,385 380,330", from: "top", to: "bottom", leg: 30 }, "400,385 400,357.5 380,357.5 380,330"],
      "close, to the right": [{ route: "100,50 140,90", from: "right", to: "left" }, "100,50 120,50 120,90 140,90"],
      "close, to the left": [{ route: "140,50 100,90", from: "left", to: "right" }, "140,50 120,50 120,90 100,90"],
      "a first bend shorter than the leg slides out to its end": [
        { route: "308,240 319,240 319,400 600,400", from: "right" }, "308,240 348,240 348,400 560,400 600,400",
      ],
      "that bend, before a diagonal": [
        { route: "308,240 319,240 319,400 500,450 600,480", from: "right" }, "308,240 348,240 348,450 560,450 560,480 600,480",
      ],
      "a single point": [{ route: "160,180" }, "160,180"],
    },
    (input) => {
      const out = enforce(input, input.route);
      const [start, end] = [poly(input.route)[0], poly(input.route).at(-1)!];
      expect(faults(poly(out), { source: input.source ? box(input.source) : undefined, target: input.target ? box(input.target) : undefined })).toEqual([]);
      // What is drawn is what is saved: enforced again, or from its stored waypoints, it does not move.
      expect(enforce(input, out)).toBe(out);
      if (!input.auto && poly(out).length > 1) expect(enforce(input, line([start, ...storableWaypoints(poly(out)), end]))).toBe(out);
      // The same drawing mirrored, upside down or on its side gives the same wire.
      const { from = "bottom", to = "left", target, source } = input;
      const turned = TURNS.map((t) => enforce({ ...input, from: t.side(from), to: t.side(to), target: target && t.box(target), source: source && t.box(source) }, t.route(input.route)));
      expect(turned).toEqual(TURNS.map((t) => t.route(out)));
      return out;
    },
  );
  // A manual route is the user's: its source card does not move it.
  const manual = { route: "360,118 280,118 280,268 200,268", ...column, auto: false };
  expect(enforce(manual, manual.route)).toBe(enforce({ ...manual, source: undefined }, manual.route));
});

it("dragging a segment moves that run alone, onto the grid or onto a neighbour, and never through the target", () => {
  const stair = "7,0 7,100 200,100 200,213";
  const grid = { origin: "0,0", step: 40, free: false };
  table(
    {
      "to the nearest grid line": [[stair, 1, 137, grid], "7,0 7,120 200,120 200,213"],
      "on a grid that passes elsewhere": [[stair, 1, 137, { ...grid, origin: "0,13" }], "7,0 7,133 200,133 200,213"],
      "under Shift, to the pixel": [[stair, 1, 208, { ...grid, free: true }], "7,0 7,208 200,208 200,213"],
      "a neighbour within half a cell wins": [[stair, 1, 208, grid], "7,0 7,213 200,213 200,213"],
      "the nearer of two neighbours": [["0,110 50,110 50,200 150,200 150,100 200,100", 2, 108, grid], "0,110 50,110 50,110 150,110 150,100 200,100"],
      "a neighbour further than that does not": [[stair, 1, 50, grid], "7,0 7,40 200,40 200,213"],
      "the grid alone": [[stair, 1, 208, { ...grid, magnet: false }], "7,0 7,200 200,200 200,213"],
      "the first run: a bend beside its card": [[stair, 0, 50, grid], "7,0 40,0 40,100 200,100 200,213"],
      "the last run": [[stair, 2, 150, grid], "7,0 7,100 160,100 160,213 200,213"],
      "a straight wire": [["0,0 200,0", 0, 77, grid], "0,0 0,80 200,80 200,0"],
      "no such run": [[stair, 3, 10, grid], stair],
      "nor before the first": [[stair, -1, 10, grid], stair],
    } as const,
    ([route, index, coord, { origin, ...opts }]) => {
      const out = line(dragSegmentOnGrid(poly(route), index, coord, { ...opts, origin: at(origin) }));
      const pulled = (t: (typeof TURNS)[number]) => line(dragSegmentOnGrid(poly(t.route(route)), index, t.across(poly(route), index, coord), { ...opts, origin: at(t.route(origin)) }));
      expect(TURNS.map(pulled)).toEqual(TURNS.map((t) => t.route(out)));
      return out;
    },
  );
  // Released on a neighbour, the two runs are one and the bend between them is gone.
  expect(line(mergeAlignedSegments(poly("7,0 7,213 200,213 200,213")))).toBe("7,0 7,213 200,213");
  expect(line(mergeAlignedSegments(poly("0,0 40,0 40,0 80,0 80,40")))).toBe("0,0 80,0 80,40");
  expect(line(mergeAlignedSegments(poly(stair)))).toBe(stair);

  // A corridor above a card, pulled down across it: it holds until it is past the card.
  const card = "121,480 160x36";
  const corridor = "240,195 240,235 240,400 81,400 81,498 121,498";
  const over = (y: number, free: boolean, t = AS_IS) => {
    const rect = box(t.box(card));
    const squared = (pts: ReturnType<typeof poly>) => enforcePerpendicularEnds(pts, t.side("bottom"), t.side("left"), 40, rect);
    const route = squared(poly(t.route("240,195 240,400 121,498")));
    expect(line(route)).toBe(t.route(corridor));
    const next = dragSegmentKeepingRun(route, 2, t.across(poly(corridor), 2, y), { origin: O, step: 40, free }, squared, rect);
    return [next.keepsRun, line(next.enforced), line([next.moved[2]])] as const;
  };
  const pulled = (y: number, free = false) => {
    const [keepsRun, enforced, corner] = over(y, free);
    expect(TURNS.map((t) => over(y, free, t))).toEqual(TURNS.map((t) => [keepsRun, t.route(enforced), t.route(corner)]));
    return keepsRun ? enforced : `held, ${corner}`;
  };
  table(
    {
      "above the card": [441, "240,195 240,235 240,440 81,440 81,498 121,498"],
      "along its top border": [484, "held, 240,480"],
      "nearer the landing than the grid": [506, "240,195 240,235 341,235 341,520 81,520 81,498 121,498"],
      "past it": [560, "240,195 240,235 341,235 341,560 81,560 81,498 121,498"],
    },
    (y) => pulled(y),
  );
  expect(pulled(506, true)).toBe("held, 240,506");
  const first = dragSegmentKeepingRun(poly("0,0 0,200 300,200"), 0, 77, { origin: O, step: 40, free: false }, (pts) => pts);
  expect([line(first.moved), first.keepsRun]).toEqual(["0,0 80,0 80,200 300,200", true]);
});

it("the clean-up of a wire: diagonals squared, stubs folded, the part inside the target clipped, the legs not stored", () => {
  table(
    {
      "from a card, down first": [[squareUp, "0,0 100,50"], "0,0 0,50 100,50"],
      "goes on its way, then turns": [[squareUp, "0,0 40,0 100,90"], "0,0 40,0 100,0 100,90"],
      "turns rather than walk back": [[squareUp, "0,0 40,0 -60,90"], "0,0 40,0 40,90 -60,90"],
      "the same, going down": [[squareUp, "0,0 0,40 90,-60"], "0,0 0,40 90,40 90,-60"],
      "one point": [[squareUp, "3,4"], "3,4"],
      "a stub out and back": [[dropSpurs, "0,0 0,50 0,20 40,20"], "0,0 0,20 40,20"],
      "a stub across": [[dropSpurs, "0,0 50,0 20,0 20,0 20,40"], "0,0 20,0 20,40"],
      "a pin on a straight run stays": [[dropSpurs, "0,0 0,20 0,50"], "0,0 0,20 0,50"],
      "nothing stored for two legs": [[storableWaypoints, "0,0 0,40 100,40 100,80"], ""],
      "only what is between them": [[storableWaypoints, "0,0 0,40 100,40 100,200 140,200"], "100,40"],
    } as const,
    ([clean, route]) => {
      const out = line(clean(poly(route)));
      // Out of a card, a diagonal goes down first: on its side, that is another corner.
      const turns = clean === squareUp && poly(route).length === 2 ? TURNS.slice(0, 3) : TURNS;
      expect(turns.map((t) => line(clean(poly(t.route(route)))))).toEqual(turns.map((t) => t.route(out)));
      return out;
    },
  );
  const card = "100,100 200x80";
  table(
    { "its end inside": ["0,0 0,140 90,140 150,140", "0,0 0,140"], "on the margin counts as inside": ["60,140 59,140", "60,140 59,140"], "its first point stays": ["150,140", "150,140"], "right through": ["200,0 200,220", "200,0"] },
    (route) => {
      const out = line(clipOutside(poly(route), box(card), 40));
      expect(TURNS.map((t) => line(clipOutside(poly(t.route(route)), box(t.box(card)), 40)))).toEqual(TURNS.map((t) => t.route(out)));
      return out;
    },
  );
});

it("an automatic route: square, out of its source, into its target from outside, around every card", () => {
  type Route = { from: string; to: string; side?: PortSide; cards?: string[]; out?: PortSide; source?: string; target?: string; stub?: number };
  const fork = { from: "560,418", to: "480,600", side: "top", out: "right", source: "400,400 160x36" } as const;
  table<Route, string>(
    {
      straight: [{ from: "0,100", to: "200,100" }, "0,100 200,100"],
      "one step in the middle": [{ from: "0,0", to: "200,120" }, "0,0 100,0 100,120 200,120"],
      "a card in the way": [{ from: "0,100", to: "300,100", cards: ["120,60 80x80"] }, "0,100 0,156 300,156 300,100"],
      "that card moved away": [{ from: "0,100", to: "300,100", cards: ["120,300 80x80"] }, "0,100 300,100"],
      "into the right": [{ from: "400,100", to: "200,100", side: "right" }, "400,100 200,100"],
      "into the right from the left": [{ from: "0,0", to: "200,100", side: "right" }, "0,0 222,0 222,100 200,100"],
      "into the top": [{ from: "200,-100", to: "200,100", side: "top" }, "200,-100 200,100"],
      "into the top from the side": [{ from: "0,0", to: "200,100", side: "top" }, "0,0 200,0 200,100"],
      "into the bottom": [{ from: "200,400", to: "200,100", side: "bottom" }, "200,400 200,100"],
      "around the card it leaves": [fork, "560,418 582,418 582,578 480,578 480,600"],
      "by a longer way out, past other cards": [
        { ...fork, stub: 45, cards: ["400,0 160x35", "200,200 160x35", "600,200 160x35"] }, "560,418 605,418 605,578 480,578 480,600",
      ],
      "backwards, into the left": [{ ...fork, to: "300,600", side: "left" }, "560,418 582,418 582,600 278,600 300,600"],
      "forwards, its own card is no matter": [{ ...fork, to: "800,600" }, "560,418 800,418 800,600"],
      "around the card it reaches": [
        {
          from: "468,133", to: "301,283", side: "left", out: "right", source: "260,100 208x65", target: "300,240 208x87",
          cards: ["40,240 208x87", "560,240 208x65"],
        },
        "468,133 490,133 490,224 279,224 279,283 301,283",
      ],
    },
    ({ from, to, side, cards = [], out, source, target, stub }) => {
      const input = {
        source: at(from), target: at(to), targetSide: side, obstacles: cards.map(box), sourceSide: out,
        sourceRect: source ? box(source) : undefined, targetRect: target ? box(target) : undefined, sourceStub: stub,
      };
      const route = routeOrthogonal(input);
      const seen = faults(route, { source: input.sourceRect, target: input.targetRect, others: input.obstacles });
      // Its run into a left side reached backwards overshoots: the edge's own route folds it, below.
      expect(seen.filter((f) => !f.startsWith("doubles back"))).toEqual([]);
      // Which way it takes depends on where it starts looking: mirrored or on its side, the wire is no longer, and as clear of the cards.
      for (const t of TURNS) {
        const [src, tgt] = [source, target].map((card) => (card ? box(t.box(card)) : undefined));
        const obstacles = cards.map((c) => box(t.box(c)));
        const again = routeOrthogonal({ ...input, source: at(t.route(from)), target: at(t.route(to)), targetSide: t.side(side ?? "left"), obstacles, sourceSide: out && t.side(out), sourceRect: src, targetRect: tgt });
        expect([length(again) <= length(route), faults(again, { source: src, target: tgt, others: obstacles }).filter((f) => !f.startsWith("doubles back"))]).toEqual([true, []]);
      }
      return line(route);
    },
  );
  table(
    { "its ends stay": ["3,5 97,5 97,211 300,211", "3,5 80,5 80,211 300,211"], "over several bends": ["0,0 50,0 50,110 170,110 170,300 300,300", "0,0 40,0 40,120 160,120 160,300 300,300"], "a straight one": ["1,2 3,2", "1,2 3,2"], "a point given twice": ["3,5 97,5 97,5 97,211 300,211", "3,5 80,5 80,211 300,211"] },
    (route) => {
      const out = line(snapPolyline(poly(route), O, 40));
      expect(TURNS.map((t) => line(snapPolyline(poly(t.route(route)), O, 40)))).toEqual(TURNS.map((t) => t.route(out)));
      return out;
    },
  );

  // The canvas's own: snapped on its grid, unless the snap lays it on a card.
  type Auto = { from: string; to: string; out: PortSide; into: PortSide; source: string; target: string; others?: string[]; loop?: string; step: number };
  const loop = {
    from: "431,330", to: "330,488", out: "bottom", into: "left", source: "327,265 208x65", target: "330,476 55x24",
    others: ["320,173 208x65", "327,385 208x65"], loop: "296,140 264x215",
  } as const;
  table<Auto, string>(
    {
      "a fan-out: over the card below, down its left": [
        {
          from: "468,133", to: "301,283", out: "right", into: "left", source: "260,100 208x65", target: "300,240 208x87",
          others: ["300,0 60x24", "40,240 208x87", "560,240 208x65", "330,420 55x24"], step: 30,
        },
        "468,133 498,133 510,133 510,210 270,210 270,283 271,283 301,283",
      ],
      "a column: straight": [
        { from: "104,60", to: "104,120", out: "bottom", into: "top", source: "0,0 208x60", target: "0,120 208x60", step: 30 }, "104,60 104,90 104,120",
      ],
      "the grid line is a neighbour's border": [
        {
          from: "248,284", to: "331,432", out: "right", into: "left", source: "40,240 208x87", target: "330,420 55x24",
          others: ["300,240 208x87", "900,900 208x87"], step: 30,
        },
        "248,284 278,284 289.5,284 289.5,432 301,432 331,432",
      ],
      "out of a loop, past the next card, S": [{ ...loop, others: [...loop.others], step: 20 }, "431,330 431,350 310,350 310,488 330,488"],
      "out of a loop, past the next card, M": [{ ...loop, others: [...loop.others], step: 30 }, "431,330 431,360 300,360 300,488 330,488"],
      "out of a loop, past the next card, L": [{ ...loop, others: [...loop.others], step: 40 }, "431,330 431,370 290,370 290,488 330,488"],
    },
    ({ from, to, out, into, source, target, others = [], loop: region, step }) => {
      const route = autoEdgeRoute({
        source: at(from), target: at(to), sourceSide: out, targetSide: into, sourceRect: box(source), targetRect: box(target),
        obstacles: [...others.map(box), ...(region ? [{ ...box(region), region: true }] : [])], step,
      });
      expect(faults(route, { source: box(source), target: box(target), others: others.map(box) })).toEqual([]);
      for (const t of TURNS) {
        const [src, tgt] = [box(t.box(source)), box(t.box(target))];
        const cards = others.map((c) => box(t.box(c)));
        const again = autoEdgeRoute({
          source: at(t.route(from)), target: at(t.route(to)), sourceSide: t.side(out), targetSide: t.side(into), sourceRect: src, targetRect: tgt,
          obstacles: [...cards, ...(region ? [{ ...box(t.box(region)), region: true }] : [])], step,
        });
        expect([length(again) <= length(route) + step, faults(again, { source: src, target: tgt, others: cards })]).toEqual([true, []]);
      }
      return line(route);
    },
  );
  // Three in a row, the first to the last: past the card in the middle, and past a loop that holds neither end.
  for (const [region, middle] of [[false, "200,60 200x80"], [true, "200,0 200x200"]] as const) {
    const [source, target, between] = ["-200,60 200x80", "600,60 200x80", middle].map(box);
    const route = autoEdgeRoute({
      source: at("0,100"), target: at("600,100"), sourceSide: "right", targetSide: "left", sourceRect: source, targetRect: target,
      obstacles: [{ ...between, region }], step: 30,
    });
    expect(faults(route, { source, target, others: [between] }).filter((f) => f.startsWith("through"))).toEqual([]);
  }
});

it("a wire given up half way leaves nothing to the next one", () => {
  wiringTrace.points = [{ x: 1, y: 2 }];
  wiringGesture.current = startGesture({ x: 0, y: 0 }, "right", 30);
  Object.assign(pendingSource, { point: { x: 0, y: 0 }, anchor: { side: "right", offset: 10 } });
  resetWiringSession();
  expect([wiringTrace, wiringGesture, pendingSource]).toEqual([{ points: [] }, { current: null }, { point: null, anchor: null }]);
});

it("an edge just drawn remembers its anchors, and its bends only when it has some", () => {
  const down = { side: "bottom", offset: 80 } as const;
  const top = { side: "top", offset: 80 } as const;
  const drop = { sourceAnchor: down, targetAnchor: top, targetSide: "top", anchorsByDrop: true, step: 40 } as const;
  const manual = (waypoints: string) => ({ mode: "manual", waypoints: poly(waypoints) });
  table<Partial<Omit<Parameters<typeof drawnEdgeLayout>[0], "traced">> & { traced: string }, object>(
    {
      "on another border": [
        { traced: "80,80 80,240 480,240 480,400" }, { target_side: "top", source_anchor: down, target_anchor: top, ...manual("80,240 480,240") },
      ],
      "whole pixels": [
        { traced: "80,80 80,240.7 480,240.7 480,400" },
        { target_side: "top", source_anchor: down, target_anchor: top, ...manual("80,241 480,241") },
      ],
      "on the left, the default side, unwritten": [
        { traced: "80,80 80,440 400,440", targetSide: "left", targetAnchor: { side: "left", offset: 40 } },
        { source_anchor: down, target_anchor: { side: "left", offset: 40 }, ...manual("80,440") },
      ],
      "on a handle of its own": [
        { traced: "80,80 80,240 500,240 500,400", anchorsByDrop: false, targetAnchor: null }, { source_anchor: down, ...manual("80,240 500,240") },
      ],
      "straight down": [
        { traced: "80,80 80,120 80,360 80,400" }, { target_side: "top", source_anchor: down, target_anchor: top },
      ],
      "no gesture": [{ traced: "", sourceAnchor: null, targetAnchor: null, targetSide: "left" }, {}],
      "no known departure: the trace as it is": [
        { traced: "0,0 0,40 90,40 90,80 130,80", sourceAnchor: null, targetAnchor: null, targetSide: "left" }, manual("90,40"),
      ],
    },
    ({ traced, ...rest }) => drawnEdgeLayout({ ...drop, ...rest, traced: poly(traced) }),
  );

  // The whole way: drawn from below towards a handle on the top, dropped before the hover is known, saved, read back.
  const { gesture } = drag("80,80", "bottom", "80,560 500,560 500,470");
  const traced = droppedPath(gesture, at("500,470"), node("start"), handle("top"), "source", 40);
  const { waypoints } = drawnEdgeLayout({ ...drop, traced, targetAnchor: null, anchorsByDrop: false });
  const back = enforcePerpendicularEnds([at("80,80"), ...waypoints!, at("500,400")], "bottom", "top", 40, CARD);
  expect(line(back)).toBe("80,80 80,120 80,560 640,560 640,360 500,360 500,400");
  expect(faults(back, { target: CARD })).toEqual([]);
});

it("a wire on the canvas: its line, its rounded corners, its arrow, its middle and the handles of its runs", () => {
  table(
    {
      line: [pathToSvg(poly("0,0 100,0 100,50")), "M 0,0 L 100,0 L 100,50"],
      "no line": [pathToSvg(poly("0,0")), ""],
      "a straight wire has no corner": [roundedPathToSvg(poly("10,20 110,20"), 8), "M 10,20 L 110,20"],
      "a rounded corner": [roundedPathToSvg(poly("10,20 110,20 110,70"), 8), "M 10,20 L 102,20 Q 110,20 110,28 L 110,70"],
      "a rounded corner after an upright run": [roundedPathToSvg(poly("0,0 0,100 50,100"), 8), "M 0,0 L 0,92 Q 0,100 8,100 L 50,100"],
      "a corner tighter than its radius": [roundedPathToSvg(poly("0,0 6,0 6,50"), 8), "M 0,0 L 3,0 Q 6,0 6,3 L 6,50"],
      "a corner before a short run": [roundedPathToSvg(poly("0,10 50,10 50,16"), 8), "M 0,10 L 47,10 Q 50,10 50,13 L 50,16"],
      "two points in one": [roundedPathToSvg(poly("0,0 10,0 10,0 10,9.999"), 8), "M 0,0 L 10,0 L 10,0 L 10,10"],
      "no rounded line": [roundedPathToSvg(poly("0,0"), 8), ""],
      "an arrow down": [arrowChevron(poly("10,10 10,110")), "6.5,105 10,110 13.5,105"],
      "an arrow to the left": [arrowChevron(poly("40,0 20,0")), "25,-3.5 20,0 25,3.5"],
      "an arrow after a run of no length": [arrowChevron(poly("0,0 0,100 0,100")), "-3.5,95 0,100 3.5,95"],
      "no arrow": [arrowChevron(poly("0,0")), ""],
    },
    (svg) => svg,
  );
  const middle = (route: string, fraction = 0.5) => {
    const p = pathPointAt(poly(route), fraction);
    if (p) expect(TURNS.map((t) => line([pathPointAt(poly(t.route(route)), fraction)!]))).toEqual(TURNS.map((t) => t.route(line([p]))));
    if (fraction === 0.5) expect(pathMidpoint(poly(route))).toEqual(p);
    return p && line([p]);
  };
  table(
    {
      "of a line": [["0,0 200,0"], "100,0"],
      "along the wire, not at the corner": [["0,0 300,0 300,60"], "180,0"],
      "over several bends": [["10,20 110,20 110,100 210,100"], "110,60"],
      "a fifth of the way": [["0,0 300,0 300,60", 0.2], "72,0"],
      "the end": [["0,0 300,0 300,60", 1], "300,60"],
      "of nothing": [["0,0"], null],
      "of no length": [["5,5 5,5"], "5,5"],
    } as Record<string, [[string, number?], string | null]>,
    ([route, fraction]) => middle(route, fraction),
  );
  expect(segmentHandles(poly("0,0 100,0 100,0 100,80"))).toEqual([
    { segmentIndex: 0, x: 50, y: 0, orientation: "horizontal" },
    { segmentIndex: 2, x: 100, y: 40, orientation: "vertical" },
  ]);
  const along = { position: "absolute", borderRadius: 2, background: "tomato", opacity: 0.9, pointerEvents: "all" };
  expect([segHandleStyle(50, 0, "horizontal", "tomato"), segHandleStyle(100, 40, "vertical", "tomato")]).toEqual([
    { ...along, transform: "translate(-50%, -50%) translate(50px, 0px)", width: 16, height: 4, cursor: "ns-resize" },
    { ...along, transform: "translate(-50%, -50%) translate(100px, 40px)", width: 4, height: 16, cursor: "ew-resize" },
  ]);
});
