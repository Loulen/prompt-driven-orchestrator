import { describe, it, expect } from "vitest";
import { statusForNode } from "./editNodeDerivation";
import type { IterationInfo } from "../../shared/generated/IterationInfo";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";

function lap(iter: number, status: NodeStatus): IterationInfo {
  return { iter, status, started_at: null, completed_at: null };
}

function run(status: NodeStatus, laps: IterationInfo[], barrierDone: boolean | null): RunState {
  return {
    loop_states: {},
    foreach_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    run_id: "run-1",
    pipeline_name: "p",
    status: "running",
    input: null,
    started_at: null,
    completed_at: null,
    nodes: {
      item: {
        frontmatter_retries: 0,
        node_id: "item",
        status,
        iter: laps.length,
        started_at: null,
        completed_at: null,
        failure_reason: null,
        iterations: laps,
      },
    },
    edges: [],
    node_defs: [],
    start_node: undefined,
    end_node: undefined,
    collection_states:
      barrierDone == null
        ? {}
        : {
            fan: { region_id: "fan", total_items: 2, done: barrierDone, entry: "item", members: ["item"] },
          },
  };
}

describe("statusForNode — a lap of an open collection (CORE-501)", () => {
  it("shows the lap that stopped rather than the last lap's completion", () => {
    const state = run("completed", [lap(1, "interrupted"), lap(2, "completed")], false);
    expect(statusForNode("item", state)).toBe("interrupted");
  });

  it("reads the node's own status once every lap completed", () => {
    const state = run("completed", [lap(1, "completed"), lap(2, "completed")], false);
    expect(statusForNode("item", state)).toBe("completed");
  });

  it("leaves a node outside an open collection to its own status", () => {
    // A bounded loop: an interrupted lap, retried at the next one, is history.
    const laps = [lap(1, "interrupted"), lap(2, "completed")];
    expect(statusForNode("item", run("completed", laps, null))).toBe("completed");
    expect(statusForNode("item", run("completed", laps, true))).toBe("completed");
  });

  it("shows an earlier lap that still runs behind a completed last lap", () => {
    const state = run("completed", [lap(1, "running"), lap(2, "completed")], false);
    expect(statusForNode("item", state)).toBe("running");
  });

  it("keeps a lap that still runs", () => {
    const state = run("running", [lap(1, "failed"), lap(2, "running")], false);
    expect(statusForNode("item", state)).toBe("running");
  });
});
