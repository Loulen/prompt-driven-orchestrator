import { describe, expect, it } from "vitest";
import type { CommandAnswer } from "../../run/api/commands";
import type { RunState } from "../../shared/generated/RunState";
import { closed, loopPipeline, onLap2, outOfLaps } from "./loopDecision.fixture";
import { lapReached, lapsOutcome, lapsTyped, loopAwaitingDecision, loopDecision, nodeNamed, routeOutcome, routeTooLate, takesLaps } from "./loopDecision";

const decide = (run: RunState, pipeline = loopPipeline()) => loopDecision(pipeline, run, "review-loop")!;
const named = (id: string) => nodeNamed(id, loopPipeline());

describe("the loop a Run waits for", () => {
  it("is the one it is out of laps on, or that was closed with no exit to follow", () => {
    expect(loopAwaitingDecision(outOfLaps())).toBe("review-loop");
    expect(loopAwaitingDecision(closed(outOfLaps()))).toBe("review-loop");
  });

  it("is none on a budget reached, on a Run that goes on, or on an old log that names no loop", () => {
    expect(loopAwaitingDecision(outOfLaps({ awaiting_reason_code: "region_budget_exhausted" }))).toBeNull();
    expect(loopAwaitingDecision(outOfLaps({ status: "running" }))).toBeNull();
    expect(loopAwaitingDecision(outOfLaps({ awaiting_region_id: undefined }))).toBeNull();
    expect(loopAwaitingDecision(null)).toBeNull();
  });
});

describe("what is decided of it", () => {
  it("names its members, its laps and its last verdict", () => {
    expect(decide(outOfLaps())).toMatchObject({
      name: "Implementer and Tester", lap: 5, cap: 5, closed: false, waiting: true, verdict: "verdict = FAIL",
    });
  });

  it("lists each exit once, on its first edge, End included", () => {
    expect(decide(outOfLaps(), loopPipeline(["ship", "ask", "ship", "end"])).exits).toEqual([
      { target: "ship", name: "Ship", edgeIndex: 2 },
      { target: "ask", name: "Ask a person", edgeIndex: 3 },
      { target: "end", name: "End", edgeIndex: 5 },
    ]);
  });

  it("leaves out a node on demand, that no route starts", () => {
    const pipeline = loopPipeline(["ship", "docs"]);
    pipeline.nodes.find((n) => n.id === "docs")!.on_demand = true;
    expect(decide(outOfLaps(), pipeline).exits.map((e) => e.target)).toEqual(["ship"]);
  });

  it("knows no cap from edits the Run does not apply yet, but the laps it ran out of", () => {
    const pipeline = loopPipeline(["ship"], 9);
    expect(loopDecision(pipeline, onLap2(), "review-loop", true)!.cap).toBeNull();
    expect(loopDecision(pipeline, outOfLaps(), "review-loop", true)!.cap).toBe(5);
    expect(loopDecision(pipeline, onLap2({ region_max_iter_overrides: { "review-loop": 6 } }), "review-loop", true)!.cap).toBe(6);
  });

  it("is nothing for a loop the pipeline no longer has", () => {
    expect(loopDecision(loopPipeline(), outOfLaps(), "gone")).toBeNull();
    expect(loopDecision(null, outOfLaps(), "review-loop")).toBeNull();
  });
});

describe("laps", () => {
  it("are given from the first lap on, on a Run that is not finished", () => {
    expect(takesLaps(onLap2(), decide(onLap2()))).toBe(true);
    const finished = onLap2({ status: "completed" });
    expect(takesLaps(finished, decide(finished))).toBe(false);
    const before = onLap2({ nodes: {}, loop_states: {} });
    expect(takesLaps(before, decide(before))).toBe(false);
  });

  it("count from the cap, or from the lap when it is past the cap", () => {
    expect(lapReached({ lap: 2, cap: 5 }, 1)).toBe(6);
    expect(lapReached({ lap: 4, cap: 3 }, 2)).toBe(6);
    expect(lapReached({ lap: 2, cap: null }, 1)).toBeNull();
  });

  it("are a whole number from 1", () => {
    expect([" 2 ", "10"].map(lapsTyped)).toEqual([2, 10]);
    expect(["0", "-1", "", " ", "1.5", "1e3", "two"].map(lapsTyped)).toEqual(Array(7).fill(null));
  });
});

describe("what a decision did", () => {
  const answer = (over: Partial<CommandAnswer>): CommandAnswer => ({ run_status: "running", ...over });
  const waiting = decide(outOfLaps());
  const ship = { name: "Ship" };

  it("names the node that started and its lap", () => {
    expect(lapsOutcome(answer({ spawned: [{ node_id: "coder", iter: 6 }] }), waiting, 1, named)).toEqual({
      text: "Implementer started, lap 6", kind: "success",
    });
    expect(routeOutcome(answer({ spawned: [{ node_id: "ship", iter: 1 }] }), ship, named).text).toBe("Ship started");
  });

  it("names the nodes the exit waits for", () => {
    expect(routeOutcome(answer({ reason: "x", waits_for: ["docs", "ask"] }), ship, named)).toEqual({
      text: "Ship waits for Docs and Ask a person", kind: "info",
    });
  });

  it("says the Run is over once End is reached", () => {
    expect(routeOutcome(answer({ run_status: "completed", reason: "run completed" }), { name: "End" }, named).text).toBe("Run completed");
  });

  it("says why nothing started", () => {
    expect(routeOutcome(answer({ noop: true, reason: "no eligible spawn" }), ship, named)).toEqual({
      text: "Nothing started: no node is ready to start", kind: "warning",
    });
    expect(lapsOutcome(answer({ noop: true, reason: "the loop is closed" }), waiting, 1, named).text).toBe("Nothing started: the loop is closed");
  });

  it("names every node that already ran without the exit", () => {
    expect(routeTooLate(["docs", "ask"], ship, named)).toBe(
      "Docs and Ask a person already ran: the run cannot continue to Ship. To run Ship, use its\u00a0▶.",
    );
  });

  it("says how far a loop at work may now go", () => {
    expect(lapsOutcome(answer({ noop: true, reason: "no eligible spawn" }), decide(onLap2()), 2, named)).toEqual({
      text: "Implementer and Tester: up to lap 7", kind: "success",
    });
  });
});
