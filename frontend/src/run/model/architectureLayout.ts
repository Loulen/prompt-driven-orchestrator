/**
 * Automatic layout of the injected « Architecture » diagram (CORE-469). The
 * agent gives structure (nested groups, nodes, typed edges), never
 * coordinates: this pure function places them. No layout library: nested
 * boxes, columns by longest path, cubic edges. Whatever the spec holds, it
 * returns a drawable result (unknown ids are dropped, a group cycle is cut).
 */

export type ArchStatus = "exists" | "new" | "adapt" | "event" | "external";
export type EdgeKind = "call" | "event" | "return" | "optional";

export interface ArchNodeSpec {
  id: string;
  title: string;
  description?: string;
  bullets?: string[];
  badges?: string[];
  status?: ArchStatus;
  group?: string;
}
export interface ArchGroupSpec {
  id: string;
  title: string;
  parent?: string;
  count?: number;
}
export interface ArchEdgeSpec {
  from: string;
  to: string;
  label?: string;
  kind?: EdgeKind;
}
export interface ArchSpec {
  nodes: readonly ArchNodeSpec[];
  groups?: readonly ArchGroupSpec[];
  edges?: readonly ArchEdgeSpec[];
  /** "LR": flow runs left to right (default). "TB": top to bottom, narrow enough for a phone. */
  direction?: "LR" | "TB";
}

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface PlacedNode extends Box {
  spec: ArchNodeSpec;
}
export interface PlacedGroup extends Box {
  spec: ArchGroupSpec;
  depth: number;
}
export interface PlacedEdge {
  spec: ArchEdgeSpec;
  kind: EdgeKind;
  path: string;
  label: { x: number; y: number } | null;
}
export interface ArchLayout {
  width: number;
  height: number;
  nodes: PlacedNode[];
  groups: PlacedGroup[];
  edges: PlacedEdge[];
}

export const NODE_W = 208;
const PAD = 14;
const GROUP_HEAD = 30;
const COL_GAP = 72;
const ROW_GAP = 18;
const LAYER_GAP = 56;
const LINE = 16;
const CHARS_PER_LINE = 30;
const MARGIN = 8;
const LABEL_CHAR = 6;
const LABEL_H = 12;

/** Height of a node card, from the lines its text takes. */
export function nodeHeight(n: ArchNodeSpec): number {
  const lines = (text: string) => Math.max(1, Math.ceil(text.length / CHARS_PER_LINE));
  let h = 14 + lines(n.title) * LINE + 8;
  if (n.description) h += lines(n.description) * (LINE - 2) + 4;
  for (const b of n.bullets ?? []) h += lines(b) * (LINE - 2);
  if (n.badges?.length || n.status) h += 22;
  return h;
}

type Ref = { kind: "node"; id: string } | { kind: "group"; id: string };
interface Sized extends Box {
  ref: Ref;
  children: Sized[];
}

export function layoutArchitecture(spec: ArchSpec): ArchLayout {
  const nodes = new Map<string, ArchNodeSpec>();
  const groups = new Map<string, ArchGroupSpec>();
  for (const g of spec.groups ?? []) if (!groups.has(g.id) && !nodes.has(g.id)) groups.set(g.id, g);
  for (const n of spec.nodes) if (!nodes.has(n.id) && !groups.has(n.id)) nodes.set(n.id, n);

  // Parent of each entity; an unknown parent or a cycle sends it to the top.
  const parent = new Map<string, string | null>();
  const rawParent = (id: string) => (nodes.get(id)?.group ?? groups.get(id)?.parent) || null;
  for (const id of [...groups.keys(), ...nodes.keys()]) {
    const p = rawParent(id);
    parent.set(id, p && groups.has(p) && p !== id ? p : null);
  }
  for (const id of groups.keys()) {
    const seen = new Set([id]);
    for (let p = parent.get(id); p; p = parent.get(p)) {
      if (seen.has(p)) {
        parent.set(id, null);
        break;
      }
      seen.add(p);
    }
  }

  const kids = new Map<string | null, Ref[]>();
  const addKid = (p: string | null, r: Ref) => kids.set(p, [...(kids.get(p) ?? []), r]);
  for (const id of groups.keys()) addKid(parent.get(id) ?? null, { kind: "group", id });
  for (const id of nodes.keys()) addKid(parent.get(id) ?? null, { kind: "node", id });

  const edges = (spec.edges ?? []).filter((e) => (nodes.has(e.from) || groups.has(e.from)) && (nodes.has(e.to) || groups.has(e.to)) && e.from !== e.to);
  const chain = (id: string): string[] => {
    const up: string[] = [];
    for (let p: string | null | undefined = id; p; p = parent.get(p)) up.unshift(p);
    return up; // root-most first, id last
  };
  // An edge seen from a container: its endpoints are the container's children holding them.
  const edgesIn = (container: string | null) => {
    const out: [string, string, EdgeKind][] = [];
    for (const e of edges) {
      const a = chain(e.from);
      const b = chain(e.to);
      let i = 0;
      while (i < a.length && i < b.length && a[i] === b[i]) i++;
      const lca = i === 0 ? null : a[i - 1];
      if (lca !== container || i >= a.length || i >= b.length) continue;
      out.push([a[i], b[i], e.kind ?? "call"]);
    }
    return out;
  };

  const place = (container: string | null): Sized[] => {
    const items: Sized[] = (kids.get(container) ?? []).map((ref) => {
      if (ref.kind === "node") return { ref, x: 0, y: 0, w: NODE_W, h: nodeHeight(nodes.get(ref.id)!), children: [] };
      const inner = place(ref.id);
      const w = Math.max(0, ...inner.map((c) => c.x + c.w)) + PAD;
      const h = Math.max(GROUP_HEAD, ...inner.map((c) => c.y + c.h)) + PAD;
      return { ref, x: 0, y: 0, w: Math.max(w, NODE_W + 2 * PAD), h, children: inner };
    });
    // Columns by longest path; edges that close a cycle (and « return » edges) do not count.
    const idx = new Map(items.map((it, i) => [it.ref.id, i]));
    const forward: [number, number][] = [];
    const out = new Map<number, number[]>();
    const state = new Map<number, 1 | 2>();
    const cand = edgesIn(container)
      .filter(([, , k]) => k !== "return")
      .map(([a, b]) => [idx.get(a)!, idx.get(b)!] as [number, number]);
    for (const [a, b] of cand) out.set(a, [...(out.get(a) ?? []), b]);
    const visit = (u: number) => {
      state.set(u, 1);
      for (const v of out.get(u) ?? []) {
        if (state.get(v) === 1) continue;
        forward.push([u, v]);
        if (!state.has(v)) visit(v);
      }
      state.set(u, 2);
    };
    items.forEach((_, i) => state.has(i) || visit(i));
    const rank = items.map(() => 0);
    for (let pass = 0; pass < items.length; pass++)
      for (const [u, v] of forward) rank[v] = Math.max(rank[v], rank[u] + 1);
    const cols: number[][] = [];
    items.forEach((_, i) => (cols[rank[i]] ??= []).push(i));
    const vertical = spec.direction === "TB";
    const top = container === null ? 0 : GROUP_HEAD;
    const left = container === null ? 0 : PAD;
    if (vertical) {
      // Layers become rows, centred on the widest one.
      const rowW = cols.map((c) => (c ?? []).reduce((s, i) => s + items[i].w, 0) + ROW_GAP * Math.max(0, (c ?? []).length - 1));
      const widest = Math.max(0, ...rowW);
      let y = top;
      for (let c = 0; c < cols.length; c++) {
        const row = cols[c] ?? [];
        let x = left + (widest - rowW[c]) / 2;
        for (const i of row) {
          items[i].x = x;
          items[i].y = y;
          x += items[i].w + ROW_GAP;
        }
        y += Math.max(0, ...row.map((i) => items[i].h)) + LAYER_GAP;
      }
      return items;
    }
    const colH = cols.map((c) => (c ?? []).reduce((s, i) => s + items[i].h, 0) + ROW_GAP * Math.max(0, (c ?? []).length - 1));
    const tallest = Math.max(0, ...colH);
    let x = left;
    for (let c = 0; c < cols.length; c++) {
      const col = cols[c] ?? [];
      let y = top + (tallest - colH[c]) / 2;
      for (const i of col) {
        items[i].x = x;
        items[i].y = y;
        y += items[i].h + ROW_GAP;
      }
      x += Math.max(0, ...col.map((i) => items[i].w)) + COL_GAP;
    }
    return items;
  };

  const top = place(null);
  const abs = new Map<string, Box>();
  const placedNodes: PlacedNode[] = [];
  const placedGroups: PlacedGroup[] = [];
  const walk = (items: Sized[], ox: number, oy: number, depth: number) => {
    for (const it of items) {
      const box = { x: ox + it.x + MARGIN, y: oy + it.y + MARGIN, w: it.w, h: it.h };
      abs.set(it.ref.id, box);
      if (it.ref.kind === "node") placedNodes.push({ ...box, spec: nodes.get(it.ref.id)! });
      else {
        placedGroups.push({ ...box, spec: groups.get(it.ref.id)!, depth });
        walk(it.children, ox + it.x, oy + it.y, depth + 1);
      }
    }
  };
  walk(top, 0, 0, 0);

  // Labels: along each curve, the first spot whose text box clears every node and earlier label.
  const taken: Box[] = [];
  // Every point a curve or a label reaches, for the drawing's bounds.
  const reach: { x: number; y: number }[] = [];
  const drawn = edges.map((e) => {
    const a = abs.get(e.from)!;
    const b = abs.get(e.to)!;
    const [p, q, horizontal] = anchors(a, b);
    const d = Math.max(24, (horizontal ? Math.abs(q.x - p.x) : Math.abs(q.y - p.y)) / 2);
    const sx = Math.sign(q.x - p.x || 1);
    const sy = Math.sign(q.y - p.y || 1);
    // Control points bent sideways by `off`: 0 is the plain curve; larger bends go around a node in the way.
    const ctrl = (off: number) => ({
      c1: horizontal ? { x: p.x + sx * d, y: p.y + off } : { x: p.x + off, y: p.y + sy * d },
      c2: horizontal ? { x: q.x - sx * d, y: q.y + off } : { x: q.x + off, y: q.y - sy * d },
    });
    const obstacles = placedNodes.filter((n) => !chain(n.spec.id).includes(e.from) && !chain(n.spec.id).includes(e.to));
    const crossings = (off: number) => {
      const { c1, c2 } = ctrl(off);
      let n = 0;
      for (let i = 1; i < 40; i++) {
        const t = i / 40;
        const m = 1 - t;
        const f = (u: number, v: number, w: number, z: number) => m * m * m * u + 3 * m * m * t * v + 3 * m * t * t * w + t * t * t * z;
        const x = f(p.x, c1.x, c2.x, q.x);
        const y = f(p.y, c1.y, c2.y, q.y);
        if (obstacles.some((o) => x > o.x && x < o.x + o.w && y > o.y && y < o.y + o.h)) n++;
      }
      return n;
    };
    const offsets = [0, -60, 60, -120, 120, -200, 200, -300, 300];
    const off = offsets.find((o) => crossings(o) === 0) ?? offsets.reduce((best, o) => (crossings(o) < crossings(best) ? o : best), 0);
    const { c1, c2 } = ctrl(off);
    const at = (t: number) => {
      const m = 1 - t;
      const f = (u: number, v: number, w: number, z: number) => m * m * m * u + 3 * m * m * t * v + 3 * m * t * t * w + t * t * t * z;
      return { x: f(p.x, c1.x, c2.x, q.x), y: f(p.y, c1.y, c2.y, q.y) };
    };
    let label: { x: number; y: number } | null = null;
    if (e.label) {
      const w = e.label.length * LABEL_CHAR + 8;
      const boxAt = (c: { x: number; y: number }): Box => ({ x: c.x - w / 2, y: c.y - 6 - LABEL_H, w, h: LABEL_H + 4 });
      // Along the curve first, then lifted or dropped by a few lines when the curve is hidden behind a node.
      const ts = Array.from({ length: 19 }, (_, i) => 0.5 + (i % 2 ? 1 : -1) * Math.ceil(i / 2) * 0.05);
      const spots = [0, -16, 16, -32, 32, -48, 48].flatMap((dy) => ts.map((t) => ({ ...at(t), y: at(t).y + dy })));
      const area = (u: Box, v: Box) => Math.max(0, Math.min(u.x + u.w, v.x + v.w) - Math.max(u.x, v.x)) * Math.max(0, Math.min(u.y + u.h, v.y + v.h) - Math.max(u.y, v.y));
      // Cost of a spot: 0 when clear, else the area it covers (the least-bad spot wins when none is clear).
      const cost = (c: { x: number; y: number }) => {
        const bx = boxAt(c);
        return [...placedNodes, ...taken].reduce((sum, o) => sum + area(bx, o), 0);
      };
      const c = spots.find((s) => cost(s) === 0) ?? spots.reduce((best, s) => (cost(s) < cost(best) ? s : best), spots[0]);
      const lb = boxAt(c);
      taken.push(lb);
      label = { x: c.x, y: c.y - 6 };
      reach.push({ x: lb.x, y: lb.y }, { x: lb.x + lb.w, y: lb.y + lb.h });
    }
    for (let i = 0; i <= 40; i++) reach.push(at(i / 40));
    return { spec: e, kind: e.kind ?? "call", pts: [p, c1, c2, q], label };
  });

  // The drawing holds every box and every curve: an edge bent around a node
  // (a return edge, often) may pass left of or above the boxes; all shifts so
  // it stays inside.
  const all = [...placedNodes, ...placedGroups];
  const x0 = Math.min(0, ...reach.map((pt) => pt.x - MARGIN));
  const y0 = Math.min(0, ...reach.map((pt) => pt.y - MARGIN));
  const x1 = Math.max(0, ...all.map((b) => b.x + b.w + MARGIN), ...reach.map((pt) => pt.x + MARGIN));
  const y1 = Math.max(0, ...all.map((b) => b.y + b.h + MARGIN), ...reach.map((pt) => pt.y + MARGIN));
  const dx = -x0;
  const dy = -y0;
  const pt = (v: { x: number; y: number }) => `${r(v.x + dx)},${r(v.y + dy)}`;
  const placedEdges = drawn.map(({ spec: e, kind, pts: [p, c1, c2, q], label }): PlacedEdge => ({
    spec: e,
    kind,
    path: `M${pt(p)} C${pt(c1)} ${pt(c2)} ${pt(q)}`,
    label: label && { x: r(label.x + dx), y: r(label.y + dy) },
  }));
  return {
    width: x1 - x0,
    height: y1 - y0,
    nodes: placedNodes.map((n) => ({ ...n, x: n.x + dx, y: n.y + dy })),
    groups: placedGroups.map((g) => ({ ...g, x: g.x + dx, y: g.y + dy })),
    edges: placedEdges,
  };
}

const r = (n: number) => Math.round(n * 10) / 10;

/** Where an edge leaves `a` and enters `b`: side to side when they sit in different columns, else top to bottom. */
function anchors(a: Box, b: Box): [{ x: number; y: number }, { x: number; y: number }, boolean] {
  if (b.x >= a.x + a.w) return [{ x: a.x + a.w, y: a.y + a.h / 2 }, { x: b.x, y: b.y + b.h / 2 }, true];
  if (a.x >= b.x + b.w) return [{ x: a.x, y: a.y + a.h / 2 }, { x: b.x + b.w, y: b.y + b.h / 2 }, true];
  if (b.y >= a.y + a.h) return [{ x: a.x + a.w / 2, y: a.y + a.h }, { x: b.x + b.w / 2, y: b.y }, false];
  return [{ x: a.x + a.w / 2, y: a.y }, { x: b.x + b.w / 2, y: b.y + b.h }, false];
}
