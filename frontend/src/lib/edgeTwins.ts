// Twin edges: automatic routes between the same two points. The router gives them one
// path, so the canvas draws each in its own lane, side by side.
import { conditionPillRect, midpointAxis, type PillSpot } from "./edgeLabels";
import { pathPointAt, segmentHandles } from "./edgePath";
import type { Point, Rect } from "./orthogonalRouter";

/** An edge among its twins. */
export interface EdgeTwins {
  /** Its lane; 0 is the router's own path. */
  lane: number;
  /** The condition pill of each lane, in order: `null` where nothing is placed by default. */
  pills: (string | null)[];
}

/** The twins of each edge, in edge order; `null` for one that has its path to itself.
 *  `path`: what two edges drawn one over the other share, `null` for a route shaped by hand. */
export function edgeTwins(edges: { path: string | null; pill: string | null }[]): (EdgeTwins | null)[] {
  const pillsOf = new Map<string, (string | null)[]>();
  const lanes = edges.map(({ path, pill }) => {
    if (path === null) return 0;
    const pills = pillsOf.get(path) ?? [];
    pillsOf.set(path, pills);
    return pills.push(pill) - 1;
  });
  return edges.map(({ path }, i) => {
    const pills = path === null ? [] : (pillsOf.get(path) ?? []);
    return pills.length > 1 ? { lane: lanes[i], pills } : null;
  });
}

/** Between two lanes: as wide as the area that takes the click on an edge. */
const LANE_GAP = 14;
/** Kept between the outer lane and the corner of a card. */
const CORNER = 4;

/** How far `lane` runs from the router's path: one side, then the other. `halfSide`: half of the
 *  shortest card side the lanes leave from or land on, which they must all fit in. */
export function laneShift(lane: number, lanes: number, halfSide: number): number {
  const outer = Math.ceil((lanes - 1) / 2);
  const gap = outer === 0 ? 0 : Math.min(LANE_GAP, Math.max(0, halfSide - CORNER) / outer);
  const shift = Math.ceil(lane / 2) * gap;
  return lane % 2 === 1 ? shift : 0 - shift;
}

/** The unit step to the right of the travel from `a` to `b`, an axis-aligned segment. */
function rightOf(a: Point, b: Point): Point {
  const dx = Math.sign(b.x - a.x);
  const dy = Math.sign(b.y - a.y);
  return Math.abs(b.x - a.x) >= Math.abs(b.y - a.y) ? { x: 0, y: dx } : { x: 0 - dy, y: 0 };
}

/** The right-angle route that runs `shift` px to the right of `points`, bends included. */
export function parallelRoute(points: Point[], shift: number): Point[] {
  const path = points.filter((p, i) => i === 0 || p.x !== points[i - 1].x || p.y !== points[i - 1].y);
  if (shift === 0 || path.length < 2) return points;
  return path.map((p, i) => {
    const into = i > 0 ? rightOf(path[i - 1], p) : null;
    const out = i < path.length - 1 ? rightOf(p, path[i + 1]) : null;
    // A bend moves with both of its segments; along a straight run they are one move.
    const across = into && out && into.x * out.x + into.y * out.y === 0 ? { x: into.x + out.x, y: into.y + out.y } : (out ?? into)!;
    return { x: p.x + shift * across.x, y: p.y + shift * across.y };
  });
}

/** Between a wire and the pill beside it. */
const PILL_CLEAR = 7;
/** Where along the wire a pill is tried: the midpoint first, then outwards. */
const PILL_STOPS = [0.5, 0.45, 0.55, 0.4, 0.6, 0.35, 0.65, 0.3, 0.7, 0.25, 0.75, 0.2, 0.8, 0.15, 0.85, 0.1, 0.9];
/** Half the length and half the width of a segment's drag handle, each with a margin. */
const HANDLE = { along: 12, across: 4 };

/** The free space between two boxes; 0 when they touch or overlap. */
function gapBetween(a: Rect, b: Rect): number {
  const dx = Math.max(a.x - b.x - b.width, b.x - a.x - a.width, 0);
  const dy = Math.max(a.y - b.y - b.height, b.y - a.y - a.height, 0);
  return Math.hypot(dx, dy);
}

/** The box around a segment, without thickness. */
const segmentBox = (a: Point, b: Point): Rect => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  width: Math.abs(b.x - a.x),
  height: Math.abs(b.y - a.y),
});

const segmentsOf = (wire: Point[]): Rect[] => wire.slice(1).map((b, i) => segmentBox(wire[i], b));

/** The free space between a box and a wire. */
const gapToWire = (box: Rect, wire: Point[]) => Math.min(...segmentsOf(wire).map((segment) => gapBetween(box, segment)));

/** Whether a segment of the wire runs along the whole box: past a bend, the pill would cover what
 *  other edges draw there. */
const runsAlong = (wire: Point[], box: Rect) =>
  segmentsOf(wire).some(
    (s) =>
      gapBetween(box, s) <= PILL_CLEAR &&
      ((s.height === 0 && s.x <= box.x && box.x + box.width <= s.x + s.width) ||
        (s.width === 0 && s.y <= box.y && box.y + box.height <= s.y + s.height)),
  );

/** The boxes of the drag handles the edge shows once selected: none on its two end legs. */
const handleBoxes = (points: Point[]): Rect[] =>
  segmentHandles(points)
    .filter((h) => h.segmentIndex !== 0 && h.segmentIndex !== points.length - 2)
    .map(({ x, y, orientation }) => {
      const [dx, dy] = orientation === "horizontal" ? [HANDLE.along, HANDLE.across] : [HANDLE.across, HANDLE.along];
      return { x: x - dx, y: y - dy, width: 2 * dx, height: 2 * dy };
    });

/** The spots tried for a pill, from the middle of the wire outwards: on each side of it, the whole
 *  pill off it, then on the wire itself, often the only room of a lane between two others. */
function pillSpots(points: Point[], label: string): PillSpot[] {
  const { width, height } = conditionPillRect({ x: 0, y: 0 }, [], label);
  return PILL_STOPS.flatMap((stop) => {
    const wire = pathPointAt(points, stop);
    if (!wire) return [];
    const off =
      midpointAxis(points, wire) === "horizontal" ? { x: 0, y: height / 2 + PILL_CLEAR } : { x: width / 2 + PILL_CLEAR, y: 0 };
    return [-1, 1, 0].map((side) => ({ at: { x: wire.x + side * off.x, y: wire.y + side * off.y }, wire }));
  });
}

/** The pill of `lane`, clear of the pills `taken`: nearer its own wire than any other lane's, so
 *  that it never reads as the condition of its twin. Without a clear spot, the least bad one: over
 *  a drag handle, then past a bend, then over a card, then by the wire of a twin. */
function lanePillSpot(lanes: Point[][], lane: number, cards: Rect[], label: string, taken: Rect[]): PillSpot {
  const own = lanes[lane];
  const others = lanes.filter((_, i) => i !== lane);
  const handles = handleBoxes(own);
  const faults = ({ at }: PillSpot) => {
    const box = conditionPillRect(at, cards, label);
    const toOwn = gapToWire(box, own);
    const covers = (rect: Rect) => gapBetween(box, rect) === 0;
    return (
      (taken.some(covers) ? 16 : 0) +
      (others.some((wire) => gapToWire(box, wire) <= toOwn) ? 8 : 0) +
      (cards.some(covers) ? 4 : 0) +
      (runsAlong(own, box) ? 0 : 2) +
      (handles.some(covers) ? 1 : 0)
    );
  };
  const onWire = ({ at, wire }: PillSpot) => at.x === wire.x && at.y === wire.y;
  let best: PillSpot = { at: own[0], wire: own[0] };
  let fewest = Infinity;
  for (const spot of pillSpots(own, label)) {
    const found = faults(spot);
    // Of two spots as bad, the one on the wire says best whose pill it is.
    if (found < fewest || (found === fewest && found > 0 && onWire(spot) && !onWire(best))) {
      best = spot;
      fewest = found;
    }
  }
  return best;
}

/** Where the condition pill `label` of an edge sits among its twins, clear of the pills `taken` and
 *  of those of the lanes before its own. `lanes`: the route of each lane. */
export function twinPillSpot(lanes: Point[][], twins: EdgeTwins, cards: Rect[], label: string, taken: Rect[]): PillSpot {
  const all = [...taken];
  for (let lane = 0; lane < twins.lane; lane++) {
    const pill = twins.pills[lane];
    if (pill) all.push(conditionPillRect(lanePillSpot(lanes, lane, cards, pill, all).at, cards, pill));
  }
  return lanePillSpot(lanes, twins.lane, cards, label, all);
}
