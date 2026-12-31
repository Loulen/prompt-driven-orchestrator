/** Tests: a loop `coder -> tester` of 5 laps, with the exits a case gives it, and a Run on it. */
import type { RunState } from "../../shared/generated/RunState";
import type { EditorPipelineDef } from "./pipeline";

const NAMES: Record<string, string> = {
  coder: "Implementer",
  tester: "Tester",
  ship: "Ship",
  ask: "Ask a person",
  docs: "Docs",
  end: "End",
};

const edge = (source: string, target: string) => ({ source: { node: source, port: "out" }, target: { node: target, port: "in" } });

export function loopPipeline(exits: string[] = ["ship"], maxIter: number | string = 5): EditorPipelineDef {
  return {
    name: "p",
    variables: {},
    nodes: Object.entries(NAMES).map(([id, name]) => ({
      id, name, type: id === "end" ? "end" : "agent", inputs: [], outputs: [{ name: "out" }], interactive: false,
    })),
    edges: [edge("coder", "tester"), edge("tester", "coder"), ...exits.map((id) => edge("tester", id))],
    loops: [{ id: "review-loop", kind: "bounded", members: ["coder", "tester"], max_iter: maxIter }],
  } as unknown as EditorPipelineDef;
}

/** Out of its 5 laps on a FAIL, `docs` at work beside the loop. */
export function outOfLaps(over: Partial<RunState> = {}): RunState {
  const node = (id: string, status: string, iter: number) => [id, { node_id: id, status, iter, iterations: [] }];
  return {
    run_id: "run-1",
    name: "Run 1",
    pipeline_name: "p",
    status: "awaiting_user",
    awaiting_reason_code: "region_exhausted",
    awaiting_reason: "exhausted — unrouted: bounded region 'review-loop'",
    awaiting_region_id: "review-loop",
    awaiting_verdict: { verdict: "FAIL" },
    nodes: Object.fromEntries([node("coder", "completed", 5), node("tester", "completed", 5), node("docs", "running", 1)]),
    node_defs: Object.entries(NAMES).map(([id, name]) => ({ id, name })),
    loop_states: { "review-loop": { loop_node_id: "review-loop", current_iter: 5, max_iter: 5, break_received: false, done: false } },
    ...over,
  } as unknown as RunState;
}

/** The same loop on its second lap. */
export function onLap2(over: Partial<RunState> = {}): RunState {
  const run = outOfLaps({ status: "running", awaiting_reason_code: undefined, awaiting_reason: undefined, awaiting_region_id: undefined, awaiting_verdict: undefined });
  run.nodes.coder!.iter = 2;
  run.nodes.coder!.status = "running";
  run.nodes.tester!.iter = 1;
  run.loop_states["review-loop"]!.current_iter = 2;
  return { ...run, ...over };
}

/** `run`, its loop closed by hand. */
export function closed(run: RunState): RunState {
  const state = run.loop_states["review-loop"]!;
  return { ...run, awaiting_reason_code: "region_ended_unrouted", loop_states: { "review-loop": { ...state, done: true } } };
}
