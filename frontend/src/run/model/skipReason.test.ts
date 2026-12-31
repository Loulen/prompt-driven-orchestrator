import { describe, expect, it } from "vitest";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunBranches } from "../../shared/generated/RunBranches";
import type { RunState } from "../../shared/generated/RunState";
import { skippedText } from "./skipReason";

const DEAD = "structurally unreachable: every incoming edge to 'fix' is dead (its producing branch was not taken)";
const edge = (from: string) => ({ source: { node: from, port: "out" }, target: { node: "fix", port: "in" } }) as EdgeDef;
const lap = (n: number | null, outcome: string, value: string) => ({
  lap: n, outcome, forced: false, read: [{ field: "verdict", value }], reason: null,
});
const from = (source: string, laps: object[]) => ({
  source_node: source, source_ports: ["out"], target_node: "fix", target_port: "in", laps, waits_for: [],
});
const run = (skip_reason: string | undefined, iter = 1) =>
  ({
    node_defs: [{ id: "test", name: "Tester" }, { id: "lint", name: "Linter" }, { id: "fix", name: "Fixer" }],
    nodes: { fix: { node_id: "fix", status: "skipped", iter, skip_reason } },
  }) as unknown as RunState;
const loop = [{ id: "l", kind: "bounded", members: ["test", "fix"] }] as unknown as LoopRegion[];

const text = (r: RunState, iter: number, answers: object[], sources = ["test"], loops?: LoopRegion[]) =>
  skippedText(r, "fix", iter, { edges: sources.map(edge), branches: { edges: answers } as unknown as RunBranches, loops });

describe("skippedText", () => {
  it("reads a loop's member at its own lap, one the daemon no longer explains included", () => {
    const laps = [lap(2, "taken", "FAIL"), lap(1, "not_taken", "PASS")];
    expect(text(run(undefined, 2), 1, [from("test", laps)], ["test"], loop)).toBe(
      "Skipped. The branch from Tester was not taken (verdict = PASS).",
    );
  });

  it("reads a loop's exit at the last lap, not at the first", () => {
    const laps = [lap(5, "not_taken", "FAIL"), lap(1, "not_taken", "RETRY")];
    expect(text(run(DEAD), 1, [from("test", laps)])).toBe("Skipped. The branch from Tester was not taken (verdict = FAIL).");
  });

  it("names every branch not taken", () => {
    const no = [lap(null, "not_taken", "x")];
    expect(text(run(DEAD), 1, [from("test", no), from("lint", no)], ["test", "lint"])).toBe(
      "Skipped. The branches from Tester and Linter were not taken.",
    );
  });

  it("falls back on the daemon's words until the branches are read, or when they do not say", () => {
    expect(text(run(DEAD), 1, [])).toBe(`Skipped. S${DEAD.slice(1)}.`);
  });

  it("keeps a person's words, and says no reason it does not know", () => {
    expect(text(run("not needed today"), 1, [from("test", [lap(null, "not_taken", "PASS")])])).toBe("Skipped. Not needed today.");
    expect(text(run(undefined), 1, [])).toBe("Skipped.");
  });
});
