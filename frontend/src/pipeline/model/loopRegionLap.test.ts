import { describe, it, expect } from "vitest";
import { regionCurrentIter, regionLapText, regionMaxIter, regionMaxIterText } from "./loopRegionLap";
import { deriveLoopRegions } from "../components/loopRegionDerivation";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import type { EditorPipelineDef } from "./pipeline";

const loop: LoopRegion = { id: "build_loop", kind: "bounded", members: ["build", "check"], max_iter: 3 };

function member(id: string, iter: number, status: NodeStatus = "completed") {
  return { node_id: id, status, iter, started_at: null, completed_at: null, failure_reason: null, iterations: [], frontmatter_retries: 0 };
}

function run(over: Partial<RunState> = {}): RunState {
  return {
    run_id: "run-1",
    pipeline_name: "p",
    status: "running",
    input: null,
    started_at: null,
    completed_at: null,
    loop_states: {},
    foreach_states: {},
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    edges: [],
    node_defs: [],
    nodes: {},
    ...over,
  } as RunState;
}

const tracked = (current_iter: number, max_iter: number) => ({
  build_loop: { loop_node_id: "build_loop", current_iter, max_iter, break_received: false, done: false },
});

/** A Run whose Retry upstream of the loop opened lap 3 with the bound raised to 5 (CORE-681). */
const relapped = (nodes: RunState["nodes"] = {}) =>
  run({ loop_states: tracked(3, 5), region_max_iter_overrides: { build_loop: 5 }, nodes });

describe("a loop's lap and bound on a Run", () => {
  it("reads the declared bound and the members' lap when nothing raised it", () => {
    const r = run({ nodes: { build: member("build", 2), check: member("check", 2, "running") } });
    expect(regionLapText(loop, r)).toBe("2/3");
  });

  it("reads the bound a Retry upstream raised, not the declared one", () => {
    const r = relapped({ build: member("build", 4, "running") });
    expect(regionMaxIter(loop, { run: r })).toBe(5);
    expect(regionLapText(loop, r)).toBe("4/5");
  });

  it("reads the lap the Retry opened while the members are reset", () => {
    // The Retry removed the members from the Run; the daemon already tracks lap 3.
    expect(regionCurrentIter(loop, relapped())).toBe(3);
    expect(regionLapText(loop, relapped())).toBe("3/5");
  });

  it("reads a raise by hand on a `$var` bound as a number", () => {
    const r = run({ region_max_iter_overrides: { build_loop: 6 }, nodes: { build: member("build", 3) } });
    expect(regionLapText({ ...loop, max_iter: "$laps" }, r)).toBe("3/6");
  });
});

describe("how many items a collection reached (CORE-676)", () => {
  const fan: LoopRegion = { id: "fan", kind: "collection", members: ["item"], over: "topics" };
  const lap = (iter: number, status: NodeStatus, started_at: string | null = "2026-12-31T10:00:00Z") => ({ iter, status, started_at, completed_at: null });
  const speaking = (iter: number, status: NodeStatus, laps: ReturnType<typeof lap>[]) =>
    run({ nodes: { item: { ...member("item", iter, status), iterations: laps } } });

  it("does not go back when its node speaks for an earlier item that asks", () => {
    const asks = speaking(1, "awaiting_user", [lap(1, "awaiting_user"), lap(2, "running"), lap(3, "completed")]);
    expect(regionCurrentIter(fan, asks)).toBe(3);
  });

  it("does not count an item that waits for its first session slot", () => {
    const capped = speaking(1, "awaiting_user", [lap(1, "awaiting_user"), lap(2, "running"), lap(3, "waiting", null)]);
    expect(regionCurrentIter(fan, capped)).toBe(2);
  });

  it("still counts an item that waits for a slot to start again", () => {
    const again = speaking(1, "awaiting_user", [lap(1, "awaiting_user"), lap(2, "running"), lap(3, "waiting")]);
    expect(regionCurrentIter(fan, again)).toBe(3);
  });
});

describe("the canvas's loop corner after a Retry upstream (CORE-681)", () => {
  const pipeline: EditorPipelineDef = {
    name: "relap",
    variables: {},
    nodes: ["build", "check"].map((id) => ({ id, name: id, type: "agent", inputs: [], outputs: [{ name: "out" }], interactive: false })),
    edges: [],
    loops: [loop],
  };

  it("counts against the raised bound, never over it", () => {
    const r = relapped({ build: member("build", 4), check: member("check", 4, "running") });
    expect(deriveLoopRegions(pipeline, r)[0].counterText).toBe("4/5");
  });

  it("is not exhausted at the declared bound once the Retry raised it", () => {
    const r = relapped({ build: member("build", 3), check: member("check", 3) });
    const parked = { ...r, status: "awaiting_user", awaiting_reason_code: "region_exhausted" } as RunState;
    expect(deriveLoopRegions(pipeline, r)[0].exhausted).toBe(false);
    // A historical park with no region named falls back to the counter: 3 of 5 is not the end.
    expect(deriveLoopRegions(pipeline, parked)[0].exhausted).toBe(false);
  });

  it("still reads the declared bound off a Run", () => {
    expect(deriveLoopRegions(pipeline, null)[0].counterText).toBe("max 3");
  });
});

const region = (max_iter: LoopRegion["max_iter"]): LoopRegion => ({
  id: "R",
  kind: "bounded",
  members: ["work"],
  max_iter,
});

const pipeline = { variables: { max_iter: { default: 5 } } };

function boundRun(over: Partial<RunState> = {}): RunState {
  return { nodes: { work: { iter: 1 } }, loop_states: {}, variables: {}, ...over } as unknown as RunState;
}

describe("regionMaxIter — the bound a Run applies (CORE-624)", () => {
  it("keeps the `$var` as written off a Run", () => {
    expect(regionMaxIterText(region("$max_iter"))).toBe("$max_iter");
    expect(regionMaxIterText(region("$max_iter"), { pipeline, run: null })).toBe("$max_iter");
    expect(regionMaxIterText(region(null))).toBe("∞");
  });

  it("reads a `$var` left on its default as the default", () => {
    expect(regionLapText(region("$max_iter"), boundRun(), pipeline)).toBe("1/5");
  });

  it("reads the value the Run was launched with", () => {
    expect(regionLapText(region("$max_iter"), boundRun({ variables: { max_iter: 3 } }), pipeline)).toBe("1/3");
  });

  it("puts the live override before the variable and the literal", () => {
    const raised = boundRun({ region_max_iter_overrides: { R: 8 } });
    expect(regionLapText(region("$max_iter"), raised, pipeline)).toBe("1/8");
    expect(regionLapText(region(2), raised, pipeline)).toBe("1/8");
  });

  it("falls back on the bound the daemon wrote on the last lap when the `$var` does not resolve", () => {
    const served = boundRun({ loop_states: { R: { loop_node_id: "R", current_iter: 1, max_iter: 4, break_received: false, done: false } } });
    expect(regionLapText(region("$max_iter"), served)).toBe("1/4");
  });

  it("invents nothing when no source resolves the `$var`", () => {
    expect(regionLapText(region("$max_iter"), boundRun())).toBe("1/$max_iter");
    expect(regionLapText(region("$max_iter"), boundRun({ variables: { max_iter: "lots" } }))).toBe("1/$max_iter");
  });

  it("reads the tab when the Run is edited for itself, its edits included", () => {
    const raised = boundRun({ region_max_iter_overrides: { R: 8 } });
    expect(regionMaxIter(region(7), { pipeline, run: raised, editing: true })).toBe(7);
    expect(regionMaxIter(region("$max_iter"), { pipeline, run: raised, editing: true })).toBe(5);
  });
});
