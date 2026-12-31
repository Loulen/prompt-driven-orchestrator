import { describe, expect, it } from "vitest";
import type { EdgeBranches } from "../../shared/generated/EdgeBranches";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LapBranch } from "../../shared/generated/LapBranch";
import { branchesOfEdges, lapOf, outcomeText, readText, waitText } from "./branches";

const lap = (extra: Partial<LapBranch> = {}): LapBranch => ({
  lap: null,
  outcome: "taken",
  forced: false,
  read: [],
  reason: null,
  ...extra,
});

const answer = (from: string, to: string, extra: Partial<EdgeBranches> = {}): EdgeBranches => ({
  source_node: from,
  source_ports: ["out"],
  target_node: to,
  target_port: "in",
  laps: [lap()],
  waits_for: [],
  ...extra,
});

const edge = (from: string, to: string): EdgeDef =>
  ({ source: { node: from, port: "out" }, target: { node: to, port: "in" } }) as EdgeDef;

describe("branchesOfEdges", () => {
  it("gives two edges between the same nodes each its own answer", () => {
    const first = answer("test", "ship", { laps: [lap({ outcome: "not_taken" })] });
    const second = answer("test", "ship");
    const read = branchesOfEdges([edge("test", "ship"), edge("test", "ship")], { edges: [first, second] });
    expect(read).toEqual([first, second]);
  });

  it("follows an edge by its ends when the pipeline on screen moved on", () => {
    const ship = answer("test", "ship");
    const read = branchesOfEdges([edge("new", "ship"), edge("test", "ship")], { edges: [answer("impl", "test"), ship] });
    expect(read).toEqual([null, ship]);
  });

  it("answers nothing before the daemon did", () => {
    expect(branchesOfEdges([edge("test", "ship")], null)).toEqual([null]);
  });
});

describe("lapOf", () => {
  const looped = answer("test", "ship", { laps: [lap({ lap: 3 }), lap({ lap: 2, outcome: "not_taken" }), lap({ lap: 1 })] });

  it("is the latest lap, or the one asked for", () => {
    expect(lapOf(looped)?.lap).toBe(3);
    expect(lapOf(looped, 2)?.outcome).toBe("not_taken");
    expect(lapOf(looped, 7)).toBeNull();
  });

  it("is the only line of an edge out of a loop, whatever the iteration", () => {
    expect(lapOf(answer("a", "b"), 4)?.outcome).toBe("taken");
  });
});

describe("the words of an answer", () => {
  it("names each outcome", () => {
    expect(outcomeText(lap())).toBe("taken");
    expect(outcomeText(lap({ forced: true }))).toBe("taken, forced");
    expect(outcomeText(lap({ outcome: "not_taken" }))).toBe("not taken");
    expect(outcomeText(lap({ outcome: "pending" }))).toBe("not judged yet");
    expect(outcomeText(lap({ outcome: "unknown" }))).toBe("cannot be judged");
  });

  it("writes what was read, and why it led nowhere", () => {
    const read = [{ field: "verdict", value: "FAIL" }];
    expect(readText(lap({ read }))).toBe("verdict = FAIL");
    expect(readText(lap({ read, reason: "no_lap_left" }))).toBe("verdict = FAIL, no lap left");
    expect(readText(lap({ reason: "missing_output" }))).toBe("its output is gone");
    expect(readText(lap({ read: [{ field: "score", value: null }] }))).toBe("score not set");
    expect(readText(lap())).toBe("");
  });

  it("names who the target waits for", () => {
    const names: Record<string, string> = { ship: "Ship", docs: "Docs", lint: "Lint" };
    const nameOf = (id: string) => names[id] ?? id;
    expect(waitText(answer("test", "ship"), nameOf)).toBeNull();
    expect(waitText(answer("test", "ship", { waits_for: ["docs"] }), nameOf)).toBe("Taken, Ship waits for Docs");
    expect(waitText(answer("test", "ship", { waits_for: ["docs", "lint"] }), nameOf)).toBe(
      "Taken, Ship waits for Docs and Lint",
    );
  });
});
