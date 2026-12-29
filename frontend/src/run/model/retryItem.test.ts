import { describe, expect, it } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { interruptedItem, runsPerItem, shownItem } from "./retryItem";

/** `work`, one lap per status, the node reading `status`. */
function work(status: NodeStatus, ...laps: NodeStatus[]): NodeState {
  const iterations = laps.map((lap, i) => ({ iter: i + 1, status: lap, started_at: "t", completed_at: null }));
  return { node_id: "work", status, iter: laps.length, iterations } as unknown as NodeState;
}

describe("runsPerItem", () => {
  const run = {
    collection_states: { fan: { region_id: "fan", total_items: 2, done: true, entry: "work", members: ["work", "polish"] } },
  } satisfies Pick<RunState, "collection_states">;

  it("is every member of a collection, its barrier fired or not", () => {
    expect(["work", "polish", "sum"].map((id) => runsPerItem(run, id))).toEqual([true, true, false]);
    expect(runsPerItem(null, "work")).toBe(false);
  });
});

describe("shownItem", () => {
  it("names the item on screen, with its own status", () => {
    const node = work("running", "completed", "running");
    expect(shownItem(node, true, 1)).toEqual({ iter: 1, status: "completed" });
    expect(shownItem(node, true, 2)).toEqual({ iter: 2, status: "running" });
  });

  it("names no lap of any other node, even an old one on screen", () => {
    expect(shownItem(work("running", "completed", "running"), false, 1)).toEqual({ status: "running" });
  });
});

describe("interruptedItem", () => {
  it("is the one on screen when it is interrupted, else the first that is", () => {
    const node = work("interrupted", "completed", "interrupted", "interrupted");
    expect(interruptedItem(node, true, 3)).toEqual({ iter: 3, status: "interrupted" });
    expect(interruptedItem(node, true, 1)).toEqual({ iter: 2, status: "interrupted" });
  });

  it("is an item whose launch failed, which has no row", () => {
    const node = { ...work("interrupted", "completed"), iter: 2 };
    expect(interruptedItem(node, true, 1)).toEqual({ iter: 2, status: "interrupted" });
  });

  it("names no lap of any other node", () => {
    expect(interruptedItem(work("interrupted", "completed", "interrupted"), false, 1)).toEqual({ status: "interrupted" });
  });
});
