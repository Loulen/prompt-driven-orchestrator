import { describe, expect, it } from "vitest";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { RunState } from "../../shared/generated/RunState";
import { chatPathOf, edgesOfRunState, nodeCounter } from "./chatPath";

const edge = (from: string, to: string, extra: Partial<EdgeDef> = {}): EdgeDef =>
  ({ source: { node: from, port: "out" }, target: { node: to, port: "in" }, ...extra }) as EdgeDef;

function run(statuses: Record<string, string>, extra: Partial<RunState> = {}): RunState {
  return {
    run_id: "r1",
    status: "running",
    node_defs: Object.keys(statuses).map((id) => ({ id, name: `Node ${id}`, node_type: "agent" })),
    nodes: Object.fromEntries(
      Object.entries(statuses).map(([id, status]) => [
        id,
        {
          node_id: id,
          status,
          iter: 0,
          completed_at: null,
          // `impl` ran first; the others started later, in order.
          started_at: status === "pending" ? null : `2026-01-01T00:0${id === "impl" ? 0 : 1}:00Z`,
        },
      ]),
    ),
    edges: [],
    loop_states: {},
    ...extra,
  } as unknown as RunState;
}

const edges = [
  edge("impl", "test"),
  edge("test", "ship", { when: { verdict: { eq: "Pass" } } }),
  edge("test", "impl", { when: { verdict: { eq: "Fail" } } }),
  edge("test", "end", { else: true }),
];

describe("chatPathOf", () => {
  const r = run(
    { impl: "completed", test: "running", ship: "pending" },
    { end_node: { id: "end", ports: [] }, loop_states: { l: { loop_node_id: "l", current_iter: 2, max_iter: 5, break_received: false, done: false } } } as Partial<RunState>,
  );
  const path = chatPathOf(r, "test", edges);

  it("names the previous node", () => {
    expect(path.previous.map((p) => p.name)).toEqual(["Node impl"]);
  });

  it("lists every exit with its readable condition, else included", () => {
    expect(path.exits.map((x) => [x.label, x.target.name])).toEqual([
      ["Verdict = Pass", "Node ship"],
      ["Verdict = Fail", "Node impl"],
      ["else", "End"],
    ]);
  });

  it("names the exit a loop out of laps follows", () => {
    const [exit] = chatPathOf(r, "test", [edge("test", "ship", { limit: true })]).exits;
    expect(exit).toMatchObject({ label: "limit reached", isLimit: true, isElse: false });
  });

  it("counts the loop on the exit going back", () => {
    expect(path.exits.map((x) => x.loop)).toEqual([null, "2/5", null]);
  });

  it("counts a loop back onto the current node itself", () => {
    const self = chatPathOf(
      run({ plan: "running", impl: "pending" }, {
        loop_states: { l: { loop_node_id: "l", current_iter: 2, max_iter: 5, break_received: false, done: false } },
      } as Partial<RunState>),
      "plan",
      [edge("plan", "impl", { when: { verdict: { eq: "READY" } } }), edge("plan", "plan", { when: { verdict: { eq: "NEEDS_INFO" } } })],
    );
    expect(self.exits.map((x) => [x.target.id, x.loop])).toEqual([["impl", null], ["plan", "2/5"]]);
    // A self-edge is no « previous » node.
    expect(self.previous).toEqual([]);
  });

  it("guesses no exit: nothing but the taken one and the loop counter", () => {
    for (const x of path.exits) expect(Object.keys(x)).not.toContain("likely");
    expect(path.exits.some((x) => x.taken)).toBe(false);
  });

  it("marks Start passed once the Run started", () => {
    const fromStart = chatPathOf(run({ impl: "running" }), "impl", [edge("start", "impl")]);
    expect(fromStart.previous).toEqual([{ id: "start", name: "Start", status: "completed" }]);
    // Start among the node definitions, with no state of its own (a real Run).
    const r = run({ impl: "running" });
    r.node_defs.push({ id: "start", name: "Start", node_type: "start" } as never);
    expect(chatPathOf(r, "impl", [edge("start", "impl")]).previous[0].status).toBe("completed");
  });

  it("leaves out of Previous a node that has not run yet, the source of the loop's back edge", () => {
    // The first lap: impl runs, test (whose Fail edge comes back to impl) has not started.
    const first = chatPathOf(run({ impl: "running", test: "pending" }), "impl", [edge("start", "impl"), ...edges]);
    expect(first.previous.map((p) => p.id)).toEqual(["start"]);
    // Second lap: test ran, it is listed.
    const second = chatPathOf(run({ impl: "running", test: "completed" }), "impl", [edge("start", "impl"), ...edges]);
    expect(second.previous.map((p) => p.id)).toEqual(["start", "test"]);
    // A node not started yet keeps the nodes before it, none of which ran either.
    const ahead = chatPathOf(run({ impl: "pending", test: "pending", ship: "pending" }), "ship", edges);
    expect(ahead.previous.map((p) => p.id)).toEqual(["test"]);
    // A join not reached yet keeps the source it still waits on.
    const join = chatPathOf(run({ impl: "completed", test: "pending", ship: "pending" }), "ship", [edge("impl", "ship"), edge("test", "ship")]);
    expect(join.previous.map((p) => p.id)).toEqual(["impl", "test"]);
  });

  it("marks an exit taken on what the daemon says, not on a target that started", () => {
    const after = run({ impl: "completed", test: "completed", ship: "running" });
    const ship = (exits: { target: { id: string }; taken: boolean }[]) => exits.find((x) => x.target.id === "ship")?.taken;
    expect(ship(chatPathOf(after, "test", edges).exits)).toBe(false);
    const target = edges.find((e) => e.target.node === "ship")!;
    const branches = {
      edges: [
        {
          source_node: "test",
          source_ports: [target.source.port!],
          target_node: "ship",
          target_port: target.target.port,
          laps: [{ lap: null, outcome: "taken" as const, forced: false, read: [], reason: null }],
          waits_for: [],
        },
      ],
    };
    expect(ship(chatPathOf(after, "test", edges, undefined, undefined, { branches }).exits)).toBe(true);
  });

  it("keeps two exits to the same node apart", () => {
    const twice = [edge("test", "ship", { when: { verdict: { eq: "A" } } }), edge("test", "ship", { else: true })];
    const { exits } = chatPathOf(run({ test: "running" }), "test", twice);
    expect(new Set(exits.map((x) => x.key)).size).toBe(2);
  });
});

describe("nodeCounter", () => {
  const laps = (iter: number, n: number) =>
    ({ iter, iterations: Array.from({ length: n }, (_, i) => ({ iter: i + 1 })) }) as never;

  it("is the loop's counter when the Path shows a loop: the head and the loop card read the same", () => {
    const r = run({ plan: "running", impl: "pending" }, {
      loop_states: { l: { loop_node_id: "l", current_iter: 2, max_iter: 5, break_received: false, done: false } },
    } as Partial<RunState>);
    Object.assign(r.nodes.plan, laps(2, 2));
    const path = chatPathOf(r, "plan", [edge("plan", "impl"), edge("plan", "plan", { when: { verdict: { eq: "NO" } } })]);
    expect(nodeCounter(r, "plan", path)).toEqual({ label: "2/5", title: "Lap 2 of 5 of the loop" });
    expect(path.exits.find((x) => x.loop)?.loop).toBe(nodeCounter(r, "plan", path)?.label);
  });

  it("reads the node's own loop, not another one open in the Run", () => {
    const open = (current_iter: number, max_iter: number) => ({ loop_node_id: "x", current_iter, max_iter, break_received: false, done: false });
    const r = run({ plan: "running", impl: "pending", other: "running" }, {
      loop_states: { side: open(3, 4), mine: open(2, 5) },
    } as Partial<RunState>);
    const back = [edge("plan", "plan", { when: { verdict: { eq: "NO" } } })];
    const loops = [
      { id: "side", kind: "bounded", members: ["other"] },
      { id: "mine", kind: "bounded", members: ["plan"] },
    ] as never;
    const path = chatPathOf(r, "plan", back, loops);
    expect(path.exits[0].loop).toBe("2/5");
    expect(nodeCounter(r, "plan", path)?.label).toBe("2/5");
    // Two loops open and no regions to tell them apart: no counter rather than another loop's.
    expect(chatPathOf(r, "plan", back).exits[0].loop).toBeNull();
  });

  it("reads the region's first lap before the daemon tracks the loop, as the canvas does", () => {
    const r = run({ plan: "running", impl: "pending" });
    Object.assign(r.nodes.plan, laps(1, 1));
    const back = [edge("plan", "impl", { when: { verdict: { eq: "READY" } } }), edge("plan", "plan", { else: true })];
    const loops = [{ id: "mine", kind: "bounded", members: ["plan"], max_iter: 5 }] as never;
    const path = chatPathOf(r, "plan", back, loops);
    expect(path.exits.map((x) => x.loop)).toEqual([null, "1/5"]);
    expect(nodeCounter(r, "plan", path)).toEqual({ label: "1/5", title: "Lap 1 of 5 of the loop" });
    // A collection region counts items, not laps: no lap counter.
    const fan = [{ id: "mine", kind: "collection", members: ["plan"] }] as never;
    expect(chatPathOf(r, "plan", back, fan).exits[1].loop).toBeNull();
  });

  it("reads a `$var` bound and a `$var` condition as the Run's value (CORE-624)", () => {
    const r = run({ plan: "running", impl: "pending" });
    Object.assign(r.nodes.plan, laps(1, 1));
    const back = [edge("plan", "impl", { when: { iter: { gte: "$max_iter" } } as never }), edge("plan", "plan", { else: true })];
    const loops = [{ id: "mine", kind: "bounded", members: ["plan"], max_iter: "$max_iter" }] as never;
    const variables = { max_iter: { default: 5 } };
    const path = chatPathOf(r, "plan", back, loops, variables);
    expect(path.exits.map((x) => [x.label, x.loop])).toEqual([["Iter ≥ 5", null], ["else", "1/5"]]);
    expect(nodeCounter(r, "plan", path, { loops, variables })?.label).toBe("1/5");
    // The launch value wins over the default; without the tab, only the launch values are known.
    const launched = { ...r, variables: { max_iter: 3 } } as RunState;
    expect(chatPathOf(launched, "plan", back, loops, variables).exits[0].label).toBe("Iter ≥ 3");
    expect(chatPathOf(r, "plan", back, loops).exits.map((x) => [x.label, x.loop])).toEqual([
      ["Iter ≥ $max_iter", null],
      ["else", "1/$max_iter"],
    ]);
  });

  it("counts an iteration read in the thread on the same denominator as the current one", () => {
    const r = run({ plan: "completed", impl: "running" }, {
      loop_states: { mine: { loop_node_id: "mine", current_iter: 2, max_iter: 5, break_received: false, done: false } },
    } as Partial<RunState>);
    Object.assign(r.nodes.plan, laps(2, 2));
    Object.assign(r.nodes.impl, laps(2, 2));
    const loops = [{ id: "mine", kind: "bounded", members: ["plan", "impl"] }] as never;
    // `plan` has no exit going back, the region holds it: the loop's lap all the same.
    const path = chatPathOf(r, "plan", [edge("plan", "impl")], loops);
    expect(nodeCounter(r, "plan", path, { loops })?.label).toBe("2/5");
    expect(nodeCounter(r, "plan", path, { loops, iter: 1 })).toEqual({ label: "1/5", title: "Lap 1 of 5 of the loop" });
    const back = chatPathOf(r, "impl", [edge("impl", "plan", { when: { verdict: { eq: "NO" } } })], loops);
    expect(nodeCounter(r, "impl", back, { loops, iter: 1 })?.label).toBe("1/5");
    // The loop closed (a finished Run): still its laps.
    const closed = { ...r, loop_states: { mine: { ...r.loop_states.mine, done: true } } } as RunState;
    expect(nodeCounter(closed, "plan", chatPathOf(closed, "plan", [edge("plan", "impl")], loops), { loops, iter: 1 })?.label).toBe("1/5");
    // Out of a loop: the iteration out of the ones it ran.
    const alone = chatPathOf(r, "plan", []);
    expect(nodeCounter(r, "plan", alone, { iter: 1 })?.label).toBe("1/2");
  });

  it("is the node's iterations out of a loop, and nothing on a first run", () => {
    const r = run({ plan: "running" });
    const path = chatPathOf(r, "plan", []);
    expect(nodeCounter(r, "plan", path)).toBeNull();
    Object.assign(r.nodes.plan, laps(2, 3));
    expect(nodeCounter(r, "plan", path)).toEqual({ label: "2/3", title: "Iteration 2 of 3" });
  });

  it("counts up to the last lap a node ran, not how many times it ran (CORE-512)", () => {
    const r = run({ plan: "running" });
    const path = chatPathOf(r, "plan", []);
    // A loop member that skipped lap 2: it ran laps 1 and 3.
    Object.assign(r.nodes.plan, { iter: 3, iterations: [{ iter: 1 }, { iter: 3 }] });
    expect(nodeCounter(r, "plan", path)).toEqual({ label: "3/3", title: "Iteration 3 of 3" });
    expect(nodeCounter(r, "plan", path, { iter: 1 })?.label).toBe("1/3");
  });
});

describe("edgesOfRunState", () => {
  it("falls back on the snapshot's edges", () => {
    const r = run({ a: "running" }, {
      edges: [{ source_node: "a", source_port: "out", target_node: "b", target_port: "in", when_clause: { x: { eq: 1 } } }],
    } as Partial<RunState>);
    expect(edgesOfRunState(r)[0].when).toEqual({ x: { eq: 1 } });
  });
});
