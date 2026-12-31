/**
 * Placement maths for the two kinds of edge label (#845).
 *
 * Both are pure functions of the drawn path, so `OrthogonalEdge` stays a
 * renderer and the placement rules (which are the reviewable part) are testable
 * without a canvas.
 *
 * This module is #845's own: the wiring-grid maths of #844 lands beside it in
 * `wiringGrid.ts`. Keeping the label rules here is what lets the two tickets be
 * implemented on the same integration branch without fighting over one file.
 */

import type { PortSide } from "../shared/generated/PortSide";
import type { Point, Rect } from "./orthogonalRouter";
import { pathPointAt } from "./edgePath";

export type LabelAxis = "horizontal" | "vertical";

/** Orientation of the segment `a → b`, or null when the two points coincide. */
export function segmentAxis(a: Point, b: Point): LabelAxis | null {
  if (Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5) return null;
  return Math.abs(b.x - a.x) >= Math.abs(b.y - a.y) ? "horizontal" : "vertical";
}

/**
 * Default placement of an output label around the base of the arrow (#845):
 * alternating sides, walking outwards — 1st left/above, 2nd right/below, 3rd
 * beyond the 1st, 4th beyond the 2nd. Which pair of sides is used depends on
 * whether the arrow *leaves* horizontally or vertically.
 *
 * `align` matters as much as the offset: a centred label straddles the
 * departure point, so anything longer than the gap disappears under the source
 * card. The label is anchored on its near edge instead and grows away from the
 * node, along the wire.
 *
 * Further ranks step out ACROSS the wire on a horizontal departure, but DOWN
 * it on a vertical one: a tag is one short line tall and a word wide, so a
 * 15 px step sideways clears the previous rank's height yet lands a vertical
 * departure's next tag half on top of the previous one (FP #845, a fan-out
 * sibling's labels read "spec sc").
 *
 * `dir` is +1 when the first segment travels right (horizontal) or down
 * (vertical), -1 otherwise.
 */
export function outputLabelPlacement(
  index: number,
  firstAxis: LabelAxis,
  dir: 1 | -1,
): { x: number; y: number; align: "start" | "end" } {
  const GAP = 9; // clearance from the card's rim, along the wire
  const ALONG = 26; // how far down a vertical first segment the labels sit
  // 20 clears the condition pill, which is centred on the stroke and ~18 tall
  // with its border: half the pill plus half a label line, so the two never
  // graze on a short edge.
  const ACROSS = 20; // first rank's clearance from the stroke
  const RANK = 15; // each further rank steps out by this much
  const rank = Math.floor(index / 2);
  const side = index % 2 === 0 ? -1 : 1;
  return firstAxis === "horizontal"
    ? { x: dir * GAP, y: side * (ACROSS + rank * RANK), align: dir > 0 ? "start" : "end" }
    : { x: side * ACROSS, y: dir * (ALONG + rank * RANK), align: side < 0 ? "end" : "start" };
}

/**
 * Whether the output labels show by default: on iff the source node declares
 * **two or more** outputs (#845). A single-output node would just be repeating
 * itself on the canvas — the panel already names the port.
 */
export function outputLabelsDefault(declaredOutputCount: number): boolean {
  return declaredOutputCount >= 2;
}

/**
 * The effective toggle: the per-edge `show_output_labels` when the author set
 * one, the count-derived default otherwise (`null`/`undefined` ⇒ unset).
 */
export function resolveOutputLabels(
  showOutputLabels: boolean | null | undefined,
  declaredOutputCount: number,
): boolean {
  return showOutputLabels ?? outputLabelsDefault(declaredOutputCount);
}

/**
 * Where the condition pill sits by default: at the path's midpoint *along* the
 * wire (#176, unchanged) but nudged off the stroke, perpendicular to the
 * segment it sits on.
 *
 * Straddling the stroke is what the pre-#845 pill did, and on a straight edge
 * that puts it exactly on top of the segment drag handle — which is also at the
 * midpoint. The pill then eats the handle's pointer events and the segment
 * cannot be dragged at all. Nudging the pill clear keeps both gestures alive.
 */
export function conditionLabelOffset(segmentAxisAt: LabelAxis): Point {
  const CLEAR = 15;
  return segmentAxisAt === "horizontal" ? { x: 0, y: -CLEAR } : { x: -CLEAR, y: 0 };
}

/**
 * Axis and direction of the path's FIRST segment — what the alternating output
 * placement is read against. A degenerate path (one point, or a zero-length
 * first segment) reads as a rightward horizontal departure, which is the shape
 * every seeded edge has.
 */
export function firstSegmentHeading(points: Point[]): { axis: LabelAxis; dir: 1 | -1 } {
  const from = points[0];
  const to = points[1] ?? points[0];
  if (!from || !to) return { axis: "horizontal", dir: 1 };
  const axis = segmentAxis(from, to) ?? "horizontal";
  const delta = axis === "horizontal" ? to.x - from.x : to.y - from.y;
  return { axis, dir: delta < 0 ? -1 : 1 };
}

/**
 * Axis and direction the arrow LEAVES its source card on — what the alternating
 * output placement is read against (#845).
 *
 * The card side the edge departs from wins over the first segment: an edge that
 * leaves the bottom rim and immediately jogs sideways has a short HORIZONTAL
 * first segment, and reading that as the departure axis puts label 0 "above"
 * the start point — i.e. back inside the card it just left, over the node's
 * name. The side says which way is out of the card; the first segment is only
 * the fallback for an edge whose source side is unknown.
 */
export function departureHeading(
  sourceSide: PortSide | null | undefined,
  points: Point[],
): { axis: LabelAxis; dir: 1 | -1 } {
  switch (sourceSide) {
    case "right":
      return { axis: "horizontal", dir: 1 };
    case "left":
      return { axis: "horizontal", dir: -1 };
    case "bottom":
      return { axis: "vertical", dir: 1 };
    case "top":
      return { axis: "vertical", dir: -1 };
    default:
      return firstSegmentHeading(points);
  }
}

/**
 * First placement slot of each edge's output labels (#845), in edge order.
 *
 * Edges that leave from the SAME departure point (same source node, same
 * source handle) share one base: placing each edge's labels from slot 0 stacks
 * the fan-out edges' tags pixel on pixel, and one hides the other until the
 * author drags it. Numbering the slots across the group walks the later edges'
 * labels outwards instead. An edge whose labels are hidden takes no slot.
 */
export function outputLabelSlots(
  edges: { departure: string; labelCount: number }[],
): number[] {
  const used = new Map<string, number>();
  return edges.map(({ departure, labelCount }) => {
    const slot = used.get(departure) ?? 0;
    used.set(departure, slot + labelCount);
    return slot;
  });
}

/** Orientation of the segment the path's midpoint falls on. */
export function midpointAxis(points: Point[], mid: Point): LabelAxis {
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i];
    const b = points[i + 1];
    const within =
      Math.min(a.x, b.x) - 0.5 <= mid.x &&
      mid.x <= Math.max(a.x, b.x) + 0.5 &&
      Math.min(a.y, b.y) - 0.5 <= mid.y &&
      mid.y <= Math.max(a.y, b.y) + 0.5;
    if (within) return segmentAxis(a, b) ?? "horizontal";
  }
  return "horizontal";
}

/** The `.cv-pill` box in canvas.css: its cap, its padding and border, and the
 *  advance of one character of its mono 10 px text. */
const PILL_CAP = 220;
const PILL_CHROME = 10;
const PILL_CHAR = 6;

/** The width a condition pill takes for `label`, before any cap. */
export function conditionPillWidth(label: string): number {
  return label.length * PILL_CHAR + PILL_CHROME;
}

/**
 * Where a condition pill meant to sit at `center` goes, and the widest it may
 * grow: between the nearest cards left and right of it on its line, less a
 * margin, between a floor that still shows a few characters and the pill's own
 * cap. Rather than shrinking against a card it was dropped beside, the pill
 * slides into the free room on its line. The pill is a 16 px line; a
 * card counts when it overlaps that line, and a card under the pill's centre
 * bounds neither side.
 */
export function conditionPillPlacement(center: Point, cards: Rect[], label: string): { x: number; maxWidth: number } {
  const FLOOR = 40;
  const MARGIN = 4;
  const HALF_HEIGHT = 8; // half the `.cv-pill` height
  let left = -Infinity;
  let right = Infinity;
  for (const c of cards) {
    if (c.y > center.y + HALF_HEIGHT || c.y + c.height < center.y - HALF_HEIGHT) continue;
    if (c.x + c.width <= center.x) left = Math.max(left, c.x + c.width + MARGIN);
    else if (c.x >= center.x) right = Math.min(right, c.x - MARGIN);
  }
  const maxWidth = Math.max(FLOOR, Math.min(PILL_CAP, right - left));
  const width = Math.min(maxWidth, conditionPillWidth(label));
  if (right - left <= width) return { x: Number.isFinite(left) ? (left + right) / 2 : center.x, maxWidth };
  const x = Math.min(Math.max(center.x, left + width / 2), right - width / 2);
  return { x, maxWidth };
}

/** The box a condition pill meant to sit at `center` takes once placed. */
export function conditionPillRect(center: Point, cards: Rect[], label: string): Rect {
  const HALF_HEIGHT = 8; // half the `.cv-pill` height
  const { x, maxWidth } = conditionPillPlacement(center, cards, label);
  const width = Math.min(maxWidth, conditionPillWidth(label));
  return { x: x - width / 2, y: center.y - HALF_HEIGHT, width, height: 2 * HALF_HEIGHT };
}

/** Where a condition pill goes: `at` its anchor, `wire` the point of the path it sits by. */
export interface PillSpot {
  at: Point;
  wire: Point;
}

/** Where a condition pill is tried, in order: spots along the wire, each on one
 *  side of it (1: above or left, as `conditionLabelOffset`), then on the other. */
interface PillOrder {
  stops: number[];
  sides: [number, number];
}

/** The midpoint first, then walking outwards towards both ends. */
const PILL_ORDER: PillOrder = { stops: [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8], sides: [1, -1] };
/** For « limit reached », under the wire near the frame it leaves: the exits of the
 *  loop run just above it, one to the same node with its own pill at the midpoint. */
export const LIMIT_PILL_ORDER: PillOrder = { stops: [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8], sides: [-1, 1] };

/**
 * Where an unpinned condition pill sits (#176, #845): beside the wire at its
 * midpoint, unless that spot covers another edge's pill or a card. It then
 * tries the other side of the wire, then spots further along it, and takes the
 * first one clear of both; failing that, the first clear of the other pills.
 * Two pills on one line hid each other: a wire that skips a card runs right
 * under the pill of the edge to that card.
 */
export function conditionPillSpot(
  points: Point[],
  cards: Rect[],
  label: string,
  taken: Rect[],
  { stops, sides }: PillOrder = PILL_ORDER,
): PillSpot {
  const overlaps = (a: Rect, b: Rect) =>
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
  const spots: PillSpot[] = [];
  for (const stop of stops) {
    const wire = pathPointAt(points, stop);
    if (!wire) break;
    const offset = conditionLabelOffset(midpointAxis(points, wire));
    for (const side of sides) {
      spots.push({ at: { x: wire.x + side * offset.x, y: wire.y + side * offset.y }, wire });
    }
  }
  if (spots.length === 0) return { at: points[0] ?? { x: 0, y: 0 }, wire: points[0] ?? { x: 0, y: 0 } };
  const box = (s: { at: Point }) => conditionPillRect(s.at, cards, label);
  const clearOfPills = (s: { at: Point }) => !taken.some((t) => overlaps(box(s), t));
  const clearOfCards = (s: { at: Point }) => !cards.some((c) => overlaps(box(s), c));
  return (
    spots.find((s) => clearOfPills(s) && clearOfCards(s)) ??
    spots.find(clearOfPills) ??
    spots[0]
  );
}

/** The spot across the wire from a condition pill, for a second label neither of them hides. */
export function acrossFromPill(points: Point[], { at, wire }: PillSpot): Point {
  // A pill on the wire itself has no side: the second label takes the default one.
  const off = at.x === wire.x && at.y === wire.y ? conditionLabelOffset(midpointAxis(points, wire)) : { x: wire.x - at.x, y: wire.y - at.y };
  return { x: wire.x + 2 * off.x, y: wire.y + 2 * off.y };
}
