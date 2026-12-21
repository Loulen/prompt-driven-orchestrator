import { describe, expect, it } from "vitest";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunState } from "../../shared/generated/RunState";
import { regionLapText, regionMaxIter, regionMaxIterText } from "./loopRegionLap";

const region = (max_iter: LoopRegion["max_iter"]): LoopRegion => ({
  id: "R",
  kind: "bounded",
  members: ["work"],
  max_iter,
});

const pipeline = { variables: { max_iter: { default: 5 } } };

function run(over: Partial<RunState> = {}): RunState {
  return { nodes: { work: { iter: 1 } }, loop_states: {}, variables: {}, ...over } as unknown as RunState;
}

describe("regionMaxIter — the bound a Run applies (CORE-624)", () => {
  it("keeps the `$var` as written off a Run", () => {
    expect(regionMaxIterText(region("$max_iter"))).toBe("$max_iter");
    expect(regionMaxIterText(region("$max_iter"), { pipeline, run: null })).toBe("$max_iter");
    expect(regionMaxIterText(region(null))).toBe("∞");
  });

  it("reads a `$var` left on its default as the default", () => {
    expect(regionLapText(region("$max_iter"), run(), pipeline)).toBe("1/5");
  });

  it("reads the value the Run was launched with", () => {
    expect(regionLapText(region("$max_iter"), run({ variables: { max_iter: 3 } }), pipeline)).toBe("1/3");
  });

  it("puts the live override before the variable and the literal", () => {
    const raised = run({ region_max_iter_overrides: { R: 8 } });
    expect(regionLapText(region("$max_iter"), raised, pipeline)).toBe("1/8");
    expect(regionLapText(region(2), raised, pipeline)).toBe("1/8");
  });

  it("falls back on the bound the daemon wrote on the last lap when the `$var` does not resolve", () => {
    const served = run({ loop_states: { R: { loop_node_id: "R", current_iter: 1, max_iter: 4, break_received: false, done: false } } });
    expect(regionLapText(region("$max_iter"), served)).toBe("1/4");
  });

  it("invents nothing when no source resolves the `$var`", () => {
    expect(regionLapText(region("$max_iter"), run())).toBe("1/$max_iter");
    expect(regionLapText(region("$max_iter"), run({ variables: { max_iter: "lots" } }))).toBe("1/$max_iter");
  });

  it("reads the tab when the Run is edited for itself, its edits included", () => {
    const raised = run({ region_max_iter_overrides: { R: 8 } });
    expect(regionMaxIter(region(7), { pipeline, run: raised, editing: true })).toBe(7);
    expect(regionMaxIter(region("$max_iter"), { pipeline, run: raised, editing: true })).toBe(5);
  });
});
