import { describe, it, expect } from "vitest";
import { deriveEdgeTrigger } from "./edgeTrigger";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { RunState } from "../shared/generated/RunState";
import type { EdgeInfo } from "../shared/generated/EdgeInfo";

const edge: EdgeDef = {
  source: { node: "reviewer", port: "verdict" },
  target: { node: "impl", port: "review" },
  when: { verdict: { eq: "FAIL" } },
};

function runState(overrides: Partial<RunState> = {}): RunState {
  const base: RunState = {
    loop_states: {},
    foreach_states: {},
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    run_id: "r1",
    status: "running",
    pipeline_name: "p",
    input: null,
    started_at: null,
    completed_at: null,
    nodes: {},
    edges: [],
    node_defs: [],
    start_node: undefined,
    end_node: undefined,
  };
  return { ...base, ...overrides };
}

describe("deriveEdgeTrigger", () => {
  it("returns null when there is no run", () => {
    expect(deriveEdgeTrigger(null, edge)).toBeNull();
  });

  it("returns null when the source node has not been evaluated yet", () => {
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "pending"), impl: nodeState("impl", "pending") },
    });
    expect(deriveEdgeTrigger(rs, edge)).toBeNull();
  });

  it("reports fired when the source completed and the target was spawned", () => {
    const rs = runState({
      nodes: {
        reviewer: nodeState("reviewer", "completed", 2),
        impl: nodeState("impl", "running"),
      },
    });
    const t = deriveEdgeTrigger(rs, edge)!;
    expect(t.fired).toBe(true);
    expect(t.iter).toBe(2);
  });

  it("names the condition of a « limit reached » edge", () => {
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "completed", 2), impl: nodeState("impl", "running") },
    });
    expect(deriveEdgeTrigger(rs, { ...edge, limit: true })!.condition).toBe("limit reached");
  });

  it("reports not fired when the source completed but the target stayed pending", () => {
    const rs = runState({
      nodes: {
        reviewer: nodeState("reviewer", "completed", 1),
        impl: nodeState("impl", "pending"),
      },
    });
    const t = deriveEdgeTrigger(rs, edge)!;
    expect(t.fired).toBe(false);
  });

  it("reports not fired when the Run pruned the target: its branch was not taken", () => {
    const nodes = (pruned: boolean) => ({
      reviewer: nodeState("reviewer", "completed", 1),
      impl: { ...nodeState("impl", "skipped"), ...(pruned ? { pruned } : {}) },
    });
    expect(deriveEdgeTrigger(runState({ nodes: nodes(true) }), edge)!.fired).toBe(false);
    // Skipped by the operator, it was reached.
    expect(deriveEdgeTrigger(runState({ nodes: nodes(false) }), edge)!.fired).toBe(true);
  });

  describe("in a loop, the edge going back to a node that already ran", () => {
    const at = (minute: number) => `2026-12-25T10:0${minute}:00.000Z`;
    /** A node whose laps started and ended at these minutes; its state is its last lap's. */
    const ran = (id: string, status: string, laps: [number | null, number | null][]) => {
      const iterations = laps.map(([started, ended], i) => ({
        iter: i + 1,
        status: (i + 1 < laps.length ? "completed" : status) as never,
        started_at: started === null ? null : at(started),
        completed_at: ended === null ? null : at(ended),
      }));
      // As the daemon does: a lap that never started leaves the node's own start as it was.
      const started = iterations.filter((it) => it.started_at).at(-1)?.started_at ?? null;
      return { ...nodeState(id, status, laps.length), started_at: started, completed_at: iterations.at(-1)!.completed_at, iterations };
    };
    const fired = (reviewer: ReturnType<typeof ran>, impl: ReturnType<typeof ran>) =>
      deriveEdgeTrigger(runState({ nodes: { reviewer, impl } }), edge)!.fired;

    it("reports not fired when the reviewer passed: the target last started before it ended", () => {
      expect(fired(ran("reviewer", "completed", [[2, 3]]), ran("impl", "completed", [[0, 1]]))).toBe(false);
    });

    it("reports not fired when the reviewer passed on the second lap, after a FAIL", () => {
      const reviewer = ran("reviewer", "completed", [[2, 3], [6, 7]]);
      expect(fired(reviewer, ran("impl", "completed", [[0, 1], [4, 5]]))).toBe(false);
    });

    it("reports fired when the target started again, even in the same millisecond", () => {
      const reviewer = ran("reviewer", "completed", [[2, 3]]);
      expect(fired(reviewer, ran("impl", "running", [[0, 1], [4, null]]))).toBe(true);
      expect(fired(reviewer, ran("impl", "running", [[0, 1], [3, null]]))).toBe(true);
    });

    it("reports fired when the target waits for a place, its last start being the lap before", () => {
      const waiting = { ...ran("impl", "waiting", [[0, 1]]), iter: 2 };
      expect(fired(ran("reviewer", "completed", [[2, 3]]), waiting)).toBe(true);
    });

    it("reports fired when the lap it asked for was settled without starting", () => {
      expect(fired(ran("reviewer", "completed", [[2, 3]]), ran("impl", "completed", [[0, 1], [null, 4]]))).toBe(true);
    });
  });

  it("carries the when_clause of the run edge as its condition", () => {
    const runEdge: EdgeInfo = {
      source_node: "reviewer",
      source_port: "verdict",
      target_node: "impl",
      target_port: "review",
      when_clause: { verdict: { eq: "FAIL" } },
    };
    const rs = runState({
      nodes: {
        reviewer: nodeState("reviewer", "completed", 1),
        impl: nodeState("impl", "running"),
      },
      edges: [runEdge],
    });
    const t = deriveEdgeTrigger(rs, edge)!;
    expect(t.condition).toContain("verdict");
  });

  it("on a Run, the condition reads a $var operand through the Run's reader (CORE-624)", () => {
    const exit: EdgeDef = { ...edge, when: { iter: { gte: "$max_iter" } } };
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "completed", 1), impl: nodeState("impl", "running") },
    });
    const read = (v: unknown) => (v === "$max_iter" ? 5 : v);
    expect(deriveEdgeTrigger(rs, exit, read)!.condition).toBe("iter ≥ 5");
    expect(deriveEdgeTrigger(rs, exit)!.condition).toBe("iter ≥ $max_iter");
  });

  it("an edge into End reads fired once its End port fired, not « not fired » (CORE-232)", () => {
    const toEnd: EdgeDef = { source: { node: "reviewer", port: "verdict" }, target: { node: "end", port: "result" } };
    const state = (fired_at: string | null, status = "completed") =>
      runState({
        status: status as RunState["status"],
        nodes: { reviewer: nodeState("reviewer", "completed") },
        end_node: { id: "end", ports: [{ port_name: "result", status: fired_at ? "fired" : "pending", reason: null, fired_at }] },
      });
    expect(deriveEdgeTrigger(state("2026-11-09T10:00:00Z"), toEnd)?.fired).toBe(true);
    expect(deriveEdgeTrigger(state(null, "running"), toEnd)?.fired).toBe(false);
    // A port the Run does not list: the Run's completion says it.
    const unlisted: EdgeDef = { ...toEnd, target: { node: "end", port: "other" } };
    expect(deriveEdgeTrigger(state("t"), unlisted)?.fired).toBe(true);
  });
});

describe("deriveEdgeTrigger — an edge into End", () => {
  const toEnd: EdgeDef = { source: { node: "reviewer", port: "out" }, target: { node: "end", port: "result" } };
  const endNode = (status: string) => ({
    id: "end",
    ports: [{ port_name: "result", status, reason: null, fired_at: status === "received" ? "t" : null }],
  });

  it("reports fired once End received the port the edge lands on", () => {
    const rs = runState({
      status: "completed",
      nodes: { reviewer: nodeState("reviewer", "completed", 1) },
      end_node: endNode("received"),
    });
    expect(deriveEdgeTrigger(rs, toEnd)!.fired).toBe(true);
  });

  it("reports not fired while End has not received it", () => {
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "completed", 1) },
      end_node: endNode("pending"),
    });
    expect(deriveEdgeTrigger(rs, toEnd)!.fired).toBe(false);
  });

  it("reads the port the edge lands under, not End's first port", () => {
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "completed", 1) },
      end_node: {
        id: "end",
        ports: [{ port_name: "other", status: "received", reason: null, fired_at: "t" }],
      },
    });
    expect(deriveEdgeTrigger(rs, toEnd)!.fired).toBe(false);
  });

  it("a multi-output edge lands under each port's own name", () => {
    const multi: EdgeDef = { source: { node: "reviewer", port: "out", ports: ["out", "notes"] }, target: { node: "end", port: "result" } };
    const rs = runState({
      nodes: { reviewer: nodeState("reviewer", "completed", 1) },
      end_node: { id: "end", ports: [{ port_name: "notes", status: "received", reason: null, fired_at: "t" }] },
    });
    expect(deriveEdgeTrigger(rs, multi)!.fired).toBe(true);
  });
});

function nodeState(id: string, status: string, iter = 0) {
  return {
    node_id: id,
    status: status as never,
    iter,
    started_at: null,
    completed_at: null,
    failure_reason: null,
    iterations: [],
    frontmatter_retries: 0,
  };
}
