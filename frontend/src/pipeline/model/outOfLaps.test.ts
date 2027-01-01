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

describe("a target that leads back to the loop", () => {
  const AGAIN = { when: { verdict: { eq: "AGAIN" } } };
  /** The loop fed by Start, and `more`. */
  const graph = (...more: EdgeDef[]): EditorPipelineDef => {
    const pipeline = loopPipeline();
    pipeline.nodes.unshift({ ...pipeline.nodes[0], id: "start", name: "Start", type: "start" });
    pipeline.edges.push(edge("start", "coder"), ...more);
    return pipeline;
  };
  const NO_LAP = /Docs leads back to this loop, which has no lap left/;

  it.each([
    ["runs before it", [edge("start", "docs"), edge("docs", "coder")]],
    ["runs before it, whatever it decides", [edge("start", "docs"), edge("docs", "coder", AGAIN), edge("docs", "end", { else: true })]],
    ["comes before a node that runs before it", [edge("start", "docs"), edge("docs", "ask"), edge("ask", "coder", AGAIN)]],
    ["runs after a node of its own start", [edge("ask", "docs"), edge("docs", "tester", AGAIN)]],
    ["feeds it always, and nothing feeds it", [edge("docs", "coder")]],
    ["comes after it and always goes back", [edge("tester", "docs", AGAIN), edge("docs", "coder")]],
  ])("is refused when it %s", (_, more) => {
    const pipeline = graph(...more);
    expect(outOfLapsRefusal(pipeline, LOOP, "docs")).toMatch(NO_LAP);
    expect(withOutOfLaps(pipeline, LOOP, "docs")).toBeNull();
    expect(outOfLapsChoices(pipeline, LOOP).find((c) => c.target === "docs")?.refused).toMatch(NO_LAP);
  });

  it.each([
    ["runs beside the loop", [edge("start", "docs"), edge("docs", "end")]],
    ["may go back or leave", [edge("docs", "coder", AGAIN), edge("docs", "end", { else: true })]],
    ["comes after it, and may go back or leave", [edge("tester", "docs", AGAIN), edge("docs", "coder", AGAIN), edge("docs", "end")]],
  ])("is taken when it %s", (_, more) => {
    const after = going(graph(...more), "docs");
    expect(outOfLapsTarget(after, LOOP)).toBe("docs");
    // The edge it has now changes nothing to the answer.
    expect(outOfLapsRefusal(after, LOOP, "docs")).toBeNull();
  });

  /** Ship delivers what the loop made, then goes back to `again` or leaves; Docs, from Start, feeds it too. */
  const delivery = (again: string) => [
    edge("start", "docs"),
    edge("docs", "ship"),
    edge("ship", again, AGAIN),
    edge("ship", "end", { else: true }),
  ];

  it.each(["ship", "docs"])("is taken when it waits for the loop, or feeds a node that does: %s", (target) => {
    const pipeline = graph(...delivery("coder"));
    pipeline.loops!.push(loop("outer", ["coder", "tester", "ship"]));
    expect(outOfLapsRefusal(pipeline, LOOP, target)).toBeNull();
    expect(outOfLapsTarget(going(pipeline, target), LOOP)).toBe(target);
  });

  /** Docs decides whether the loop runs, beside Start; Ship may send the work back to it. */
  const planned = (order: string[]) => {
    const pipeline = graph(
      edge("start", "docs"), edge("docs", "coder", AGAIN), edge("docs", "end", { else: true }),
      edge("ship", "docs", AGAIN), edge("ship", "end", { else: true }),
    );
    pipeline.loops!.push(loop("outer", order));
    return pipeline;
  };

  it("is refused when the loop around both starts at it, though what follows the loop goes back to it", () => {
    const pipeline = planned(["docs", "coder", "tester", "ship"]);
    expect(outOfLapsRefusal(pipeline, LOOP, "docs")).toMatch(NO_LAP);
    expect(outOfLapsRefusal(pipeline, LOOP, "ship")).toBeNull();
    // The edge written by hand closes no loop that would change the answer.
    pipeline.edges.push(edge("tester", "docs", { limit: true }));
    expect(outOfLapsRefusal(pipeline, LOOP, "docs")).toMatch(NO_LAP);
  });

  it("is taken when the loop around both starts at the loop itself: the daemon then holds it", () => {
    expect(outOfLapsRefusal(planned(["coder", "tester", "docs", "ship"]), LOOP, "docs")).toBeNull();
  });

  it("is taken when it waits for the loop through another node", () => {
    const pipeline = graph(
      edge("ship", "ask"), edge("start", "docs"), edge("docs", "ask"),
      edge("ask", "coder", AGAIN), edge("ask", "end", { else: true }),
    );
    for (const target of ["ship", "ask", "docs"]) expect(outOfLapsRefusal(pipeline, LOOP, target)).toBeNull();
  });

  it.each([
    ["always", {}],
    ["on a condition", AGAIN],
  ])("is refused when the loop starts after it, though a node after the loop goes back to it: %s", (_, more) => {
    const pipeline = graph(...delivery("ask"), edge("start", "ask"), edge("ask", "coder", more));
    pipeline.edges = pipeline.edges.filter((e) => !(e.source.node === "start" && e.target.node === "coder"));
    pipeline.loops!.push(loop("outer", ["ask", "coder", "tester", "ship"]));
    expect(outOfLapsRefusal(pipeline, LOOP, "ask")).toMatch(/Ask a person leads back to this loop/);
    expect(outOfLapsRefusal(pipeline, LOOP, "ship")).toBeNull();
    // Entered by Ship, which Docs feeds: the loop then starts after both.
    pipeline.loops![1].members = ["ship", "ask", "coder", "tester"];
    for (const target of ["ask", "ship", "docs"]) expect(outOfLapsRefusal(pipeline, LOOP, target)).toMatch(/leads back/);
  });

  it("says so of an edge written by hand, which stays", () => {
    const pipeline = graph(edge("start", "docs"), edge("docs", "coder"), edge("tester", "docs", { limit: true }));
    expect(outOfLapsRefusal(pipeline, LOOP, "docs")).toMatch(NO_LAP);
    expect(outOfLapsTarget(pipeline, LOOP)).toBe("docs");
    expect(limits(going(pipeline, "ask")).map((e) => e.target.node)).toEqual(["ask"]);
  });

  it("makes the loop the edge closes, as any drawn edge, and takes it away with the edge", () => {
    const after = going(graph(edge("docs", "coder", AGAIN)), "docs");
    expect(loopIds(after)).toEqual(["coder+tester", "coder+tester+docs"]);
    expect(loopIds(going(after, "ask"))).toEqual(["coder+tester"]);
    expect(loopIds(going(after, null))).toEqual(["coder+tester"]);
  });
});
