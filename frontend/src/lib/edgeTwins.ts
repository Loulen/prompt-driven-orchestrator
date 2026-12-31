// Twin edges: automatic routes between the same two points. The router gives them one
// path, so the canvas draws each in its own lane, side by side.
import { conditionPillRect, conditionPillSpot } from "./edgeLabels";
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

/** Where the condition pill of an edge sits, clear of the pills `taken` and of those of its twins
 *  in the lanes before its own. `shiftOf`: how far a lane runs from the router's path. */
export function twinPillSpot(
  points: Point[],
  cards: Rect[],
  label: string,
  taken: Rect[],
  twins: EdgeTwins | null,
  shiftOf: (lane: number) => number,
): { at: Point; wire: Point } {
  const all = [...taken];
  for (let lane = 0; twins && lane < twins.lane; lane++) {
    const pill = twins.pills[lane];
    if (!pill) continue;
    const wire = parallelRoute(points, shiftOf(lane) - shiftOf(twins.lane));
    all.push(conditionPillRect(conditionPillSpot(wire, cards, pill, all).at, cards, pill));
  }
  return conditionPillSpot(points, cards, label, all);
}
