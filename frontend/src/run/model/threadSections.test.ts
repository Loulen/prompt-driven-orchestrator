import { describe, expect, it } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import { lastSectionOf, sectionAtLine, threadSections } from "./threadSections";

type Iter = { iter: number; status: string; started_at: string | null; completed_at?: string | null; interactive?: boolean };

const node = (id: string, status: string, iterations: Iter[], over: Record<string, unknown> = {}) => ({
  node_id: id,
  status,
  iter: iterations.length ? iterations[iterations.length - 1].iter : 1,
  started_at: iterations.length ? iterations[iterations.length - 1].started_at : null,
  completed_at: null,
  iterations: iterations.map((i) => ({ completed_at: null, ...i })),
  ...over,
});

const at = (min: number) => `2026-12-08T12:${String(min).padStart(2, "0")}:00Z`;

function run(nodes: ReturnType<typeof node>[], types: Record<string, string> = {}, status = "running"): RunState {
  return {
    run_id: "r",
    status,
    pipeline_name: "p",
    node_defs: nodes.map((n) => ({ id: n.node_id, name: n.node_id.toUpperCase(), node_type: types[n.node_id] ?? "agent" })),
    nodes: Object.fromEntries(nodes.map((n) => [n.node_id, n])),
  } as unknown as RunState;
}

describe("threadSections", () => {
  it("is one section per iteration that started, in the order they started", () => {
    const r = run([
      node("review", "running", [
        { iter: 1, status: "completed", started_at: at(10) },
        { iter: 2, status: "running", started_at: at(30) },
      ]),
      node("analyst", "completed", [
        { iter: 1, status: "completed", started_at: at(5) },
        { iter: 2, status: "completed", started_at: at(20) },
      ]),
      node("later", "pending", []),
    ]);
    expect(threadSections(r).map((s) => s.key)).toEqual(["analyst/1", "review/1", "analyst/2", "review/2"]);
  });

  it("names each section, with its status, its times and whether its session lives", () => {
    const r = run([
      node("review", "awaiting_user", [
        { iter: 1, status: "completed", started_at: at(1), completed_at: at(2) },
        { iter: 2, status: "running", started_at: at(3), interactive: true },
      ]),
    ]);
    const [first, second] = threadSections(r);
    expect(first).toMatchObject({ name: "REVIEW", status: "completed", startedAt: at(1), completedAt: at(2), live: false, iter: 1 });
    // The node's own status is the freshest for its current iteration.
    expect(second).toMatchObject({ status: "awaiting_user", live: true, interactive: true, iter: 2 });
  });

  it("leaves out scripts and structural nodes, which have no conversation", () => {
    const r = run(
      [node("s", "completed", [{ iter: 1, status: "completed", started_at: at(1) }]), node("a", "running", [{ iter: 1, status: "running", started_at: at(2) }])],
      { s: "script" },
    );
    expect(threadSections(r).map((s) => s.nodeId)).toEqual(["a"]);
  });

  it("places the nodes running alongside at their start, like any section", () => {
    const r = run([
      node("x", "running", [{ iter: 1, status: "running", started_at: at(8) }]),
      node("y", "running", [{ iter: 1, status: "running", started_at: at(4) }]),
    ]);
    const sections = threadSections(r);
    expect(sections.map((s) => s.nodeId)).toEqual(["y", "x"]);
    expect(sections.every((s) => s.live)).toBe(true);
  });

  it("reads a node with no iteration list from its own state, and an archived Run as not live", () => {
    const r = run([node("a", "running", [], { started_at: at(1), iter: 1 })], {}, "archived");
    expect(threadSections(r)).toEqual([expect.objectContaining({ key: "a/1", startedAt: at(1), live: false })]);
  });

  it("puts an iteration with no start time last, in the pipeline's order", () => {
    const r = run([
      node("a", "running", [{ iter: 1, status: "running", started_at: null }]),
      node("b", "completed", [{ iter: 1, status: "completed", started_at: at(1) }]),
    ]);
    // `a`'s current iteration takes the node's start, null here too.
    expect(threadSections(r).map((s) => s.key)).toEqual(["b/1", "a/1"]);
  });
});

describe("lastSectionOf", () => {
  it("is the node's latest iteration in the thread", () => {
    const r = run([
      node("a", "running", [
        { iter: 1, status: "completed", started_at: at(1) },
        { iter: 2, status: "running", started_at: at(5) },
      ]),
      node("b", "completed", [{ iter: 1, status: "completed", started_at: at(3) }]),
    ]);
    const sections = threadSections(r);
    expect(lastSectionOf(sections, "a")?.key).toBe("a/2");
    expect(lastSectionOf(sections, "b")?.key).toBe("b/1");
    expect(lastSectionOf(sections, "ghost")).toBeNull();
  });
});

describe("sectionAtLine", () => {
  const boxes = [
    { key: "a", top: 0, bottom: 100 },
    { key: "b", top: 100, bottom: 300 },
    { key: "c", top: 310, bottom: 400 },
  ];
  it("is the section the reading line crosses", () => {
    expect(sectionAtLine(boxes, 50)).toBe("a");
    expect(sectionAtLine(boxes, 100)).toBe("b");
    expect(sectionAtLine(boxes, 399)).toBe("c");
  });
  it("is the first above them all, the one above a gap, the last under them all", () => {
    expect(sectionAtLine(boxes, -20)).toBe("a");
    expect(sectionAtLine(boxes, 305)).toBe("b");
    expect(sectionAtLine(boxes, 900)).toBe("c");
    expect(sectionAtLine([], 10)).toBeNull();
  });
});
