import { describe, expect, it } from "vitest";
import { layoutArchitecture, type ArchSpec, type Box } from "./architectureLayout";

const inside = (inner: Box, outer: Box) =>
  inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h;
const overlap = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const n = (id: string, group?: string) => ({ id, title: id.toUpperCase(), group });

describe("layoutArchitecture", () => {
  it("puts the target of a call to the right of its source", () => {
    const l = layoutArchitecture({ nodes: [n("a"), n("b"), n("c")], edges: [{ from: "a", to: "b" }, { from: "b", to: "c" }] });
    const x = (id: string) => l.nodes.find((p) => p.spec.id === id)!.x;
    expect(x("a")).toBeLessThan(x("b"));
    expect(x("b")).toBeLessThan(x("c"));
    expect(l.edges).toHaveLength(2);
  });

  it("stacks layers top to bottom in TB direction, narrower than left to right", () => {
    const spec: ArchSpec = { nodes: [n("a"), n("b"), n("c"), n("d")], edges: [{ from: "a", to: "b" }, { from: "b", to: "c" }, { from: "c", to: "d" }] };
    const lr = layoutArchitecture(spec);
    const tb = layoutArchitecture({ ...spec, direction: "TB" });
    const y = (id: string) => tb.nodes.find((p) => p.spec.id === id)!.y;
    expect(y("a")).toBeLessThan(y("b"));
    expect(y("c")).toBeLessThan(y("d"));
    expect(tb.width).toBeLessThan(lr.width / 2);
    for (const a of tb.nodes) for (const b of tb.nodes) if (a !== b) expect(overlap(a, b)).toBe(false);
  });

  it("keeps a node inside its group, and a group inside its parent", () => {
    const spec: ArchSpec = {
      groups: [{ id: "outer", title: "Outer" }, { id: "inner", title: "Inner", parent: "outer" }],
      nodes: [n("a", "inner"), n("b", "inner"), n("c", "outer"), n("d")],
      edges: [{ from: "a", to: "b" }, { from: "inner", to: "c" }],
    };
    const l = layoutArchitecture(spec);
    const box = (id: string) => [...l.nodes, ...l.groups].find((p) => p.spec.id === id)!;
    expect(inside(box("a"), box("inner"))).toBe(true);
    expect(inside(box("inner"), box("outer"))).toBe(true);
    expect(inside(box("c"), box("outer"))).toBe(true);
    expect(overlap(box("inner"), box("c"))).toBe(false);
    expect(overlap(box("outer"), box("d"))).toBe(false);
    expect(box("inner")).toMatchObject({ depth: 1 });
  });

  it("never overlaps two nodes", () => {
    const nodes = Array.from({ length: 8 }, (_, i) => n(`n${i}`));
    const l = layoutArchitecture({ nodes, edges: [{ from: "n0", to: "n1" }, { from: "n0", to: "n2" }, { from: "n1", to: "n3" }] });
    for (const a of l.nodes) for (const b of l.nodes) if (a !== b) expect(overlap(a, b)).toBe(false);
  });

  it("survives a cycle, a return edge, an unknown endpoint and a group cycle", () => {
    const l = layoutArchitecture({
      groups: [{ id: "g1", title: "G1", parent: "g2" }, { id: "g2", title: "G2", parent: "g1" }],
      nodes: [n("a", "g1"), n("b"), n("c", "ghost")],
      edges: [{ from: "a", to: "b" }, { from: "b", to: "a" }, { from: "b", to: "a", kind: "return" }, { from: "a", to: "nowhere" }, { from: "a", to: "a" }],
    });
    expect(l.nodes).toHaveLength(3);
    expect(l.groups).toHaveLength(2);
    expect(l.edges).toHaveLength(3);
    for (const e of l.edges) expect(e.path).not.toContain("NaN");
    expect(Number.isFinite(l.width) && Number.isFinite(l.height)).toBe(true);
  });

  it("keeps the first of two nodes sharing an id, and labels an edge at its middle", () => {
    const l = layoutArchitecture({ nodes: [n("a"), { id: "a", title: "Second" }, n("b")], edges: [{ from: "a", to: "b", label: "calls", kind: "event" }] });
    expect(l.nodes.map((p) => p.spec.title)).toEqual(["A", "B"]);
    expect(l.edges[0].kind).toBe("event");
    expect(l.edges[0].label).not.toBeNull();
  });

  it("puts an edge label above the curve, between its two ends", () => {
    const l = layoutArchitecture({ nodes: [n("a"), n("b")], edges: [{ from: "a", to: "b", label: "calls" }] });
    const [, sx, sy, , , , , ex] = l.edges[0].path.match(/M([\d.]+),([\d.]+) C([\d.]+),([\d.]+) ([\d.]+),([\d.]+) ([\d.]+),([\d.]+)/)!.map(Number) as number[];
    const label = l.edges[0].label!;
    expect(label.x).toBeGreaterThan(sx);
    expect(label.x).toBeLessThan(ex);
    expect(label.y).toBeLessThan(sy);
  });

  it("keeps edge labels off every node and apart from each other, even for an edge that spans a column", () => {
    const l = layoutArchitecture({
      nodes: [n("a"), n("b"), n("c")],
      edges: [
        { from: "a", to: "b", label: "lays out" },
        { from: "b", to: "c", label: "polls" },
        { from: "a", to: "c", label: "sends reply" },
      ],
    });
    const boxes = l.edges.map((e) => ({ x: e.label!.x - (e.spec.label!.length * 6 + 8) / 2, y: e.label!.y - 12, w: e.spec.label!.length * 6 + 8, h: 12 }));
    for (const b of boxes) for (const node of l.nodes) expect(overlap(b, node)).toBe(false);
    for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) expect(overlap(boxes[i], boxes[j])).toBe(false);
  });

  it("finds a clear spot for a long label on an edge hidden behind a middle node, in a crowded graph", () => {
    const l = layoutArchitecture({
      groups: [{ id: "fe", title: "Frontend" }],
      nodes: [n("chat", "fe"), n("store", "fe"), n("layout", "fe"), n("api"), n("run")],
      edges: [
        { from: "chat", to: "store", label: "reads" },
        { from: "chat", to: "layout", label: "lays out" },
        { from: "layout", to: "api", label: "polls" },
        { from: "chat", to: "api", label: "sends reply" },
        { from: "api", to: "run", label: "streams events", kind: "event" },
      ],
    });
    const boxes = l.edges.map((e) => ({ x: e.label!.x - (e.spec.label!.length * 6 + 8) / 2, y: e.label!.y - 12, w: e.spec.label!.length * 6 + 8, h: 12 }));
    for (const b of boxes) for (const node of l.nodes) expect(overlap(b, node)).toBe(false);
    for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) expect(overlap(boxes[i], boxes[j])).toBe(false);
  });

  it("routes an edge around the node standing between its ends", () => {
    const l = layoutArchitecture({
      groups: [{ id: "fe", title: "Frontend" }],
      nodes: [n("chat", "fe"), n("layout", "fe"), n("api")],
      edges: [
        { from: "chat", to: "layout" },
        { from: "layout", to: "api" },
        { from: "chat", to: "api", label: "sends reply" },
      ],
    });
    const mid = l.nodes.find((x) => x.spec.id === "layout")!;
    for (const e of l.edges.filter((x) => x.spec.from === "chat" && x.spec.to === "api")) {
      const [p0, c1, c2, p1] = (e.path.match(/-?\d+(\.\d+)?,-?\d+(\.\d+)?/g) ?? []).map((s) => s.split(",").map(Number));
      for (let i = 1; i < 40; i++) {
        const t = i / 40;
        const m = 1 - t;
        const f = (k: number) => m * m * m * p0[k] + 3 * m * m * t * c1[k] + 3 * m * t * t * c2[k] + t * t * t * p1[k];
        const inside = f(0) > mid.x && f(0) < mid.x + mid.w && f(1) > mid.y && f(1) < mid.y + mid.h;
        expect(inside).toBe(false);
      }
    }
  });

  it("is empty and finite for an empty spec", () => {
    expect(layoutArchitecture({ nodes: [] })).toMatchObject({ nodes: [], edges: [], groups: [] });
  });

  it("keeps a return edge bent around a node inside the drawing (inline, CORE-482)", () => {
    const l = layoutArchitecture({
      direction: "TB",
      nodes: [n("a"), n("b"), n("c")],
      edges: [{ from: "a", to: "b" }, { from: "b", to: "c" }, { from: "c", to: "a", kind: "return", label: "redirect" }],
    });
    // Points along each cubic curve (its control points may lie outside; the stroke does not).
    const coords = l.edges.flatMap((e) => {
      const [p, c1, c2, q] = [...e.path.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => ({ x: Number(m[1]), y: Number(m[2]) }));
      return Array.from({ length: 21 }, (_, i) => {
        const t = i / 20;
        const m = 1 - t;
        const f = (u: number, v: number, w: number, z: number) => m * m * m * u + 3 * m * m * t * v + 3 * m * t * t * w + t * t * t * z;
        return { x: f(p.x, c1.x, c2.x, q.x), y: f(p.y, c1.y, c2.y, q.y) };
      });
    });
    expect(coords.length).toBeGreaterThan(0);
    for (const c of coords) {
      expect(c.x).toBeGreaterThanOrEqual(0);
      expect(c.x).toBeLessThanOrEqual(l.width);
      expect(c.y).toBeGreaterThanOrEqual(0);
      expect(c.y).toBeLessThanOrEqual(l.height);
    }
    for (const b of [...l.nodes, ...l.groups]) expect(inside(b, { x: 0, y: 0, w: l.width, h: l.height })).toBe(true);
  });
});
