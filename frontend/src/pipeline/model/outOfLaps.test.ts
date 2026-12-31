import { describe, expect, it } from "vitest";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import { limitedLoop } from "../../lib/limitEdge";
import { serializePipeline } from "../../lib/serializePipeline";
import { loopPipeline } from "./loopDecision.fixture";
import { outOfLapsChoices, outOfLapsRefusal, outOfLapsTarget, withOutOfLaps } from "./outOfLaps";
import type { EditorPipelineDef } from "./pipeline";

const LOOP = "review-loop";
const edge = (from: string, to: string, more: Partial<EdgeDef> = {}): EdgeDef => ({
  source: { node: from, port: "out" },
  target: { node: to, port: "out" },
  ...more,
});
const loop = (id: string, members: string[]): LoopRegion => ({ id, kind: "bounded", members, max_iter: 5 });

/** `pipeline` once the loop goes to `target`; the test fails when nothing changed. */
function going(pipeline: EditorPipelineDef, target: string | null, regionId = LOOP): EditorPipelineDef {
  const next = withOutOfLaps(pipeline, regionId, target);
  if (!next) throw new Error("nothing changed");
  return { ...pipeline, ...next };
}
const limits = (pipeline: EditorPipelineDef) => pipeline.edges.filter((e) => e.limit);
const loopIds = (pipeline: EditorPipelineDef) => pipeline.loops?.map((l) => l.members.join("+"));

describe("where a loop goes when its laps run out", () => {
  it("waits for the person without an edge", () => {
    expect(outOfLapsTarget(loopPipeline(), LOOP)).toBeNull();
  });

  it("adds one edge, from the member that asks for one more lap, and touches no other", () => {
    const before = loopPipeline(["ship"]);
    const after = going(before, "ask");
    expect(outOfLapsTarget(after, LOOP)).toBe("ask");
    expect(after.edges.slice(0, -1)).toEqual(before.edges);
    expect(after.edges.at(-1)).toEqual(edge("tester", "ask", { limit: true }));
  });

  it("carries every output the edge back carries", () => {
    const pipeline = loopPipeline();
    pipeline.edges[1] = { ...pipeline.edges[1], source: { node: "tester", ports: ["review", "log"] } };
    expect(limits(going(pipeline, "ask"))[0].source).toEqual({ node: "tester", ports: ["review", "log"] });
  });

  it("goes to End, on the input End declares", () => {
    const pipeline = loopPipeline();
    pipeline.nodes.find((n) => n.id === "end")!.inputs = [{ name: "result" }];
    expect(limits(going(pipeline, "end"))[0].target).toEqual({ node: "end", port: "result" });
  });

  it("puts a new target in the place of the former one, without what was placed for it", () => {
    const pipeline = loopPipeline(["ship"]);
    pipeline.edges.splice(
      2,
      0,
      edge("coder", "ask", {
        limit: true,
        mode: "manual",
        waypoints: [{ x: 1, y: 2 }],
        target_side: "top",
        condition_label_pos: { x: 3, y: 4 },
        below_nodes: true,
      }),
    );
    const after = going(pipeline, "docs");
    // Drawn from « coder » by hand: it stays so.
    expect(after.edges[2]).toEqual(edge("coder", "docs", { limit: true, below_nodes: true }));
    expect(limits(after)).toHaveLength(1);
    expect(after.edges).toHaveLength(pipeline.edges.length);
  });

  it("leaves one edge of the several a file may hold, and none to wait", () => {
    const pipeline = loopPipeline();
    pipeline.edges.push(edge("tester", "ask", { limit: true }), edge("coder", "docs", { limit: true }));
    expect(limits(going(pipeline, "ship")).map((e) => e.target.node)).toEqual(["ship"]);
    expect(limits(going(pipeline, null))).toEqual([]);
  });

  it("changes nothing for the target it has, nor to wait when it waits", () => {
    expect(withOutOfLaps(loopPipeline(), LOOP, null)).toBeNull();
    expect(withOutOfLaps(going(loopPipeline(), "ask"), LOOP, "ask")).toBeNull();
  });

  it("writes no `limit` in the file once it waits again", () => {
    const before = loopPipeline();
    const after = going(going(before, "ask"), null);
    expect(serializePipeline(after)).toBe(serializePipeline(before));
    expect(serializePipeline(after)).not.toContain("limit");
  });
});

describe("the nodes a loop may go to", () => {
  it("are those outside it, End last", () => {
    const pipeline = loopPipeline();
    pipeline.nodes.unshift(pipeline.nodes.pop()!);
    expect(outOfLapsChoices(pipeline, LOOP).map((c) => c.name)).toEqual(["Ship", "Ask a person", "Docs", "End"]);
  });

  it("are neither a member, nor Start, nor a node that runs on demand", () => {
    const pipeline = loopPipeline();
    pipeline.nodes.push({ ...pipeline.nodes[0], id: "start", name: "Start", type: "start" });
    pipeline.nodes.find((n) => n.id === "docs")!.on_demand = true;
    expect(outOfLapsRefusal(pipeline, LOOP, "coder")).toBe("Pick a node outside the loop");
    expect(outOfLapsRefusal(pipeline, LOOP, "start")).toMatch(/Nothing leads to Start/);
    expect(outOfLapsRefusal(pipeline, LOOP, "docs")).toMatch(/Docs runs on demand/);
    expect(outOfLapsRefusal(pipeline, LOOP, "ask")).toBeNull();
    for (const target of ["coder", "start", "docs"]) expect(withOutOfLaps(pipeline, LOOP, target)).toBeNull();
    // Named in the menu, with why it cannot be picked; Start is no place to go.
    const choices = outOfLapsChoices(pipeline, LOOP);
    expect(choices.find((c) => c.target === "docs")?.refused).toMatch(/on demand/);
    expect(choices.some((c) => c.target === "start")).toBe(false);
  });
});

describe("loops in one another", () => {
  /** `coder <-> tester`, then `docs` back to `coder`: the outer loop holds the three. */
  const nested = (): EditorPipelineDef => {
    const pipeline = loopPipeline([]);
    pipeline.edges.push(edge("tester", "docs"), edge("docs", "coder"));
    pipeline.loops!.push(loop("outer", ["coder", "tester", "docs"]));
    return pipeline;
  };

  it("each has its own edge, from a member that speaks for it", () => {
    const both = going(going(nested(), "ask"), "ship", "outer");
    expect(outOfLapsTarget(both, LOOP)).toBe("ask");
    expect(outOfLapsTarget(both, "outer")).toBe("ship");
    expect(limits(both).map((e) => limitedLoop(both, e)?.id)).toEqual([LOOP, "outer"]);
    expect(outOfLapsTarget(going(both, null), "outer")).toBe("ship");
  });

  it("the outer one is refused when each of its nodes is in an inner one", () => {
    const pipeline = nested();
    pipeline.loops!.push(loop("alone", ["docs"]));
    expect(outOfLapsRefusal(pipeline, "outer", "ship")).toMatch(/in a loop inside it/);
  });
});

describe("a target before the loop", () => {
  /** `docs` leads into the loop. */
  const upstream = () => {
    const pipeline = loopPipeline();
    pipeline.edges.push(edge("docs", "coder"));
    return pipeline;
  };

  it("makes the loop the edge closes, as any drawn edge", () => {
    const after = going(upstream(), "docs");
    expect(loopIds(after)).toEqual(["coder+tester", "coder+tester+docs"]);
    expect(outOfLapsTarget(after, LOOP)).toBe("docs");
  });

  it("takes that loop away with the edge", () => {
    expect(loopIds(going(going(upstream(), "docs"), "ask"))).toEqual(["coder+tester"]);
    expect(loopIds(going(going(upstream(), "docs"), null))).toEqual(["coder+tester"]);
  });
});
