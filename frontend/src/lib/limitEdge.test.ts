import { describe, expect, it } from "vitest";
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { EditorNodeDef } from "../pipeline/model/pipeline";
import { limitDeparture, limitedLoop, limitFrameId } from "./limitEdge";

const nodes = ["a", "b", "c", "ask"].map((id) => ({ id }) as EditorNodeDef);
const loop = (id: string, members: string[], kind: LoopRegion["kind"] = "bounded") =>
  ({ id, kind, members, max_iter: 2 }) as LoopRegion;
const edge = (from: string, to: string, limit = true): EdgeDef => ({
  source: { node: from, port: "out" },
  target: { node: to, port: "in" },
  limit,
});

describe("the loop a « limit reached » edge leaves", () => {
  const nested = { nodes, loops: [loop("outer", ["a", "b", "c"]), loop("inner", ["a", "b"])] };

  it("is the innermost one that holds its source and not its target", () => {
    expect(limitedLoop(nested, edge("b", "ask"))?.id).toBe("inner");
    expect(limitedLoop(nested, edge("b", "c"))?.id).toBe("inner");
    expect(limitedLoop(nested, edge("c", "ask"))?.id).toBe("outer");
  });

  it("is none inside the loop, outside of any, on a collection, nor for another edge", () => {
    expect(limitedLoop(nested, edge("a", "b"))).toBeNull();
    expect(limitedLoop(nested, edge("ask", "a"))).toBeNull();
    expect(limitedLoop({ nodes, loops: [loop("each", ["a"], "collection")] }, edge("a", "ask"))).toBeNull();
    expect(limitedLoop(nested, edge("b", "ask", false))).toBeNull();
  });
});

describe("where a « limit reached » edge leaves from", () => {
  it("is the frame of its loop", () => {
    expect(limitFrameId({ nodes, loops: [loop("laps", ["a", "b"])] }, edge("b", "ask"))).toBe("region-laps");
  });

  it("is its source card when the loop has no frame: one node", () => {
    expect(limitFrameId({ nodes, loops: [loop("laps", ["a"])] }, edge("a", "ask"))).toBeNull();
    expect(limitFrameId({ nodes, loops: [loop("laps", ["a", "deleted"])] }, edge("a", "ask"))).toBeNull();
  });

  it("is on the right side, near the bottom, never above the middle", () => {
    expect(limitDeparture({ x: 10, y: 20, width: 300, height: 200 })).toEqual({ x: 310, y: 184 });
    expect(limitDeparture({ x: 0, y: 0, width: 300, height: 40 })).toEqual({ x: 300, y: 20 });
  });
});
