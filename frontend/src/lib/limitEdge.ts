// The « limit reached » edge of a bounded loop (`limit: true`): which loop it speaks
// for, and the frame it leaves from on the canvas. The daemon owns the rule
// (`limited_loop`, pdo-pipeline) and says what is wrong with a misplaced one.
import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";

/** What the canvas, the panel and the Path call it. */
export const LIMIT_LABEL = "limit reached";

/** The xyflow node that draws the frame of a loop. */
export function regionFrameId(regionId: string): string {
  return `region-${regionId}`;
}

type Graph = Pick<EditorPipelineDef, "nodes" | "loops">;

/** The bounded loop a « limit reached » edge leaves: the innermost one that holds its
 *  source and not its target. `null` for any other edge. */
export function limitedLoop(pipeline: Graph, edge: EdgeDef): LoopRegion | null {
  if (edge.limit !== true) return null;
  const left = (pipeline.loops ?? []).filter(
    (r) => r.kind === "bounded" && r.members.includes(edge.source.node) && !r.members.includes(edge.target.node),
  );
  return left.reduce<LoopRegion | null>((a, r) => (a && a.members.length <= r.members.length ? a : r), null);
}

/** The frame a « limit reached » edge leaves from. `null` when it leaves from its
 *  source card, as any edge does: a loop of one node has no frame. */
export function limitFrameId(pipeline: Graph, edge: EdgeDef): string | null {
  const loop = limitedLoop(pipeline, edge);
  const drawn = loop?.members.filter((id) => pipeline.nodes.some((n) => n.id === id)) ?? [];
  return loop && drawn.length > 1 ? regionFrameId(loop.id) : null;
}

/** How far above the bottom of the frame the edge leaves: clear of the block a parked
 *  loop shows there. */
const ABOVE_THE_BOTTOM = 36;

/** Where a « limit reached » edge leaves the frame: its right side, near the bottom. */
export function limitDeparture(frame: { x: number; y: number; width: number; height: number }): { x: number; y: number } {
  return { x: frame.x + frame.width, y: frame.y + Math.max(frame.height / 2, frame.height - ABOVE_THE_BOTTOM) };
}
