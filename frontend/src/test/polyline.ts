import type { Point, Rect } from "../lib/orthogonalRouter";

/** A polyline as a drawing reads: « 0,0 40,0 40,80 ». */
export const poly = (text: string): Point[] =>
  text.split(" ").filter(Boolean).map((p) => {
    const [x, y] = p.split(",").map(Number);
    return { x, y };
  });

export const line = (points: Point[]) => points.map((p) => `${p.x},${p.y}`).join(" ");

/** A rectangle written « x,y wxh ». */
export const box = (text: string): Rect => {
  const [x, y, width, height] = text.split(/[ ,x]/).map(Number);
  return { x, y, width, height };
};

/** What a reader would see wrong in a wire: a diagonal, a run back over itself,
 *  a segment through a card (its departure and landing legs may touch theirs). */
export function faults(points: Point[], cards: { source?: Rect; target?: Rect; others?: Rect[] } = {}): string[] {
  const out: string[] = [];
  const cuts = (pts: Point[], r: Rect) =>
    pts.some((b, i) => {
      if (i === 0) return false;
      const a = pts[i - 1];
      return (
        Math.max(a.x, b.x) > r.x && Math.min(a.x, b.x) < r.x + r.width &&
        Math.max(a.y, b.y) > r.y && Math.min(a.y, b.y) < r.y + r.height
      );
    });
  points.forEach((b, i) => {
    if (i === 0) return;
    const [a, c] = [points[i - 1], points[i + 1]];
    if (a.x !== b.x && a.y !== b.y) out.push(`diagonal at ${line([a, b])}`);
    if (c && ((a.y === b.y && b.y === c.y && (b.x - a.x) * (c.x - b.x) < 0) || (a.x === b.x && b.x === c.x && (b.y - a.y) * (c.y - b.y) < 0)))
      out.push(`doubles back at ${line([a, b, c])}`);
  });
  if (cards.source && cuts(points.slice(1), cards.source)) out.push("through its source card");
  if (cards.target && cuts(points.slice(0, -1), cards.target)) out.push("through its target card");
  if (cards.others?.some((r) => cuts(points, r))) out.push("through another card");
  return out;
}

const SIDES = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] } as const;
type Side = keyof typeof SIDES;

/** Ways to look at a drawing: as it is, then the seven others, mirrored, upside down, turned on its side. */
export const [AS_IS, ...TURNS] = [[1, 1, 0], [-1, 1, 0], [1, -1, 0], [-1, -1, 0], [1, 1, 1], [-1, 1, 1], [1, -1, 1], [-1, -1, 1]].map(([sx, sy, swap]) => {
  const xy = (x: number, y: number) => {
    const [a, b] = [x * sx || 0, y * sy || 0];
    return swap ? { x: b, y: a } : { x: a, y: b };
  };
  const point = (p: Point) => xy(p.x, p.y);
  return {
    route: (text: string) => line(poly(text).map(point)),
    box: (text: string) => {
      const { x, y, width, height } = box(text);
      const [a, b] = [point({ x, y }), point({ x: x + width, y: y + height })];
      return `${Math.min(a.x, b.x)},${Math.min(a.y, b.y)} ${Math.abs(a.x - b.x)}x${Math.abs(a.y - b.y)}`;
    },
    /** Where a run is pulled to: `coord` is across the run that starts at `index`. */
    across: (points: Point[], index: number, coord: number) => {
      const [from, to] = [points[index], points[index + 1]];
      if (!from || !to) return coord;
      const q = point(from.y === to.y ? { x: from.x, y: coord } : { x: coord, y: from.y });
      return point(from).x === point(to).x ? q.x : q.y;
    },
    side: (side: Side) => {
      const [dx, dy] = SIDES[side];
      const to = xy(dx, dy);
      return (Object.keys(SIDES) as Side[]).find((s) => SIDES[s][0] === to.x && SIDES[s][1] === to.y)!;
    },
  };
});
