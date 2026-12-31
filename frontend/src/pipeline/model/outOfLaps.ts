/**
 * What a bounded loop does when its laps run out: wait for the person, or follow
 * its « limit reached » edge (`limit: true`, `lib/limitEdge.ts`). The menu « Out of
 * laps » and the handle of the loop's frame both read and write that edge here.
 */
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EdgeSource } from "../../shared/generated/EdgeSource";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import { primaryPort } from "../../lib/edgePorts";
import { limitedLoop } from "../../lib/limitEdge";
import { detectCycles, materializeMissingRegions } from "../../lib/loopRegions";
import type { EditorPipelineDef } from "./pipeline";

/** Where a drop lands on its target's card; absent, the edge is routed on its own. */
export type Landing = Pick<EdgeDef, "target_side" | "target_anchor">;

/** One line of the menu: a node the loop may go to. */
export interface OutOfLapsChoice {
  target: string;
  name: string;
  /** Why it cannot be picked, `null` when it can. */
  refused: string | null;
}

type Graph = Pick<EditorPipelineDef, "nodes" | "edges" | "loops">;

const boundedLoop = (pipeline: Graph, regionId: string): LoopRegion | null =>
  (pipeline.loops ?? []).find((r) => r.id === regionId && r.kind === "bounded") ?? null;

const isLimitOf = (pipeline: Graph, loop: LoopRegion) => (edge: EdgeDef) =>
  limitedLoop(pipeline, edge)?.id === loop.id;

/** Where the loop goes when its laps run out; `null`: it waits for the person. */
export function outOfLapsTarget(pipeline: Graph, regionId: string): string | null {
  const loop = boundedLoop(pipeline, regionId);
  return (loop && pipeline.edges.find(isLimitOf(pipeline, loop))?.target.node) ?? null;
}

/**
 * The output the edge to `target` leaves with. The daemon hands over the output of
 * the member that asked for one more lap, so the edge is drawn from one that asks:
 * the source of an edge back to where the loop starts. Only a member whose edge
 * speaks for this loop, and not for one nested in it, will do.
 */
function limitSource(pipeline: Graph, loop: LoopRegion, target: string): EdgeSource | null {
  const members = new Set(loop.members);
  const inside = pipeline.edges.filter((e) => members.has(e.source.node) && members.has(e.target.node));
  const entered = (id: string) => pipeline.edges.some((e) => e.target.node === id && !members.has(e.source.node));
  const entry = loop.members.find(entered) ?? loop.members[0];
  const candidates: EdgeSource[] = [
    ...pipeline.edges.filter(isLimitOf(pipeline, loop)).map((e) => e.source),
    ...inside.filter((e) => e.target.node === entry).map((e) => e.source),
    ...pipeline.nodes
      .filter((n) => members.has(n.id))
      .map((n) => ({ node: n.id, port: n.outputs[0]?.name ?? "out" })),
  ];
  const speaksForLoop = (source: EdgeSource) =>
    isLimitOf(pipeline, loop)({ source, target: { node: target, port: "" }, limit: true });
  return candidates.find(speaksForLoop) ?? null;
}

/** What `from` leads to, itself included, `next` giving the neighbours of a node. A
 *  node that `stops` is reached, not crossed. */
function reached(from: string[], next: (id: string) => string[], stops: (id: string) => boolean): string[] {
  const seen = new Set(from);
  for (const id of seen) if (!stops(id)) next(id).forEach((n) => seen.add(n));
  return [...seen];
}

/**
 * Does `target` run before `loop`, or always lead back to it? The laps are not counted
 * from the start again, so it would lead to a loop that has none left. A node that comes
 * after the loop and goes back on a condition may also leave: neither it nor what feeds
 * it is one of them.
 */
function leadsBack(pipeline: Graph, loop: LoopRegion, target: string): boolean {
  const isMember = (id: string) => loop.members.includes(id);
  const isLimit = isLimitOf(pipeline, loop);
  const edges = pipeline.edges.filter((e) => !isLimit(e));
  const along = (via: EdgeDef[]) => (id: string) => via.filter((e) => e.source.node === id).map((e) => e.target.node);
  const feeders = (id: string) => edges.filter((e) => e.target.node === id).map((e) => e.source.node);
  const isSure = (e: EdgeDef) => e.when == null && !e.else && !e.limit;
  if (reached([target], along(edges.filter(isSure)), isMember).some(isMember)) return true;

  // What starts without the loop: Start, or a node that nothing feeds.
  const starts = pipeline.nodes
    .filter((n) => n.id !== target && !isMember(n.id) && !n.on_demand && feeders(n.id).length === 0)
    .map((n) => n.id);
  if (!reached([target], feeders, isMember).some((id) => starts.includes(id))) return false;

  // The loop leads to it, and starts without it: a node the loop starts after is no such
  // node, even when what follows the loop goes back to it.
  const fedByLoop = new Set(reached(loop.members, along(edges), () => false));
  const comesAfter = (id: string) =>
    fedByLoop.has(id) && reached(starts, along(edges), (n) => n === id || isMember(n)).some(isMember);
  return reached([target], along(edges), (id) => isMember(id) || comesAfter(id)).some(isMember);
}

/** Why the loop cannot go to `target` when its laps run out; `null` when it can. */
export function outOfLapsRefusal(pipeline: Graph, regionId: string, target: string): string | null {
  const loop = boundedLoop(pipeline, regionId);
  const node = pipeline.nodes.find((n) => n.id === target);
  if (!loop || !node) return "This loop or this node is gone";
  if (loop.members.includes(target)) return "Pick a node outside the loop";
  if (node.type === "start") return "Nothing leads to Start: pick another node";
  // No route starts a node that runs on demand (ADR-0086).
  if (node.on_demand) return `${node.name || target} runs on demand: nothing starts it but its ▶`;
  if (leadsBack(pipeline, loop, target)) return `${node.name || target} leads back to this loop, which has no lap left`;
  if (!limitSource(pipeline, loop, target)) return "Every node of this loop is in a loop inside it: set it on that one";
  return null;
}

/** The nodes outside the loop, in the order of the pipeline, End last. */
export function outOfLapsChoices(pipeline: Graph, regionId: string): OutOfLapsChoice[] {
  const members = new Set(boundedLoop(pipeline, regionId)?.members);
  const outside = pipeline.nodes.filter((n) => !members.has(n.id) && n.type !== "start");
  const isEnd = (n: (typeof outside)[number]) => n.type === "end";
  return [...outside.filter((n) => !isEnd(n)), ...outside.filter(isEnd)].map((n) => ({
    target: n.id,
    name: n.name || n.id,
    refused: outOfLapsRefusal(pipeline, regionId, n.id),
  }));
}

/** The edge that takes `former`'s place, toward `target`. What was placed for the
 *  former target (its route, its labels) goes with it. */
function limitEdgeTo(pipeline: Graph, source: EdgeSource, target: string, landing: Landing, former?: EdgeDef): EdgeDef {
  const node = pipeline.nodes.find((n) => n.id === target);
  const kept: Partial<EdgeDef> = {};
  if (former?.show_output_labels != null) kept.show_output_labels = former.show_output_labels;
  if (former?.below_nodes) kept.below_nodes = true;
  if (former?.reason && former.target.node === target) kept.reason = former.reason;
  return {
    source: { ...source },
    target: { node: target, port: node?.inputs[0]?.name ?? primaryPort(source) },
    limit: true,
    ...kept,
    ...landing,
  };
}

/** Do `edges` still lead from each member of `loop` to every other one? */
function isCycle(pipeline: Graph, loop: LoopRegion, edges: EdgeDef[]): boolean {
  const members = new Set(loop.members);
  const inside = edges.filter((e) => members.has(e.source.node) && members.has(e.target.node));
  return detectCycles(pipeline.nodes, inside).some((cycle) => cycle.length === members.size);
}

/** The loops of `pipeline` once its edges are `edges`: one more for a cycle the new
 *  edge closes, as any drawn edge makes; without those only the former one closed. */
function loopsOnceEdgesAre(pipeline: Graph, edges: EdgeDef[]): LoopRegion[] {
  const isOpened = (r: LoopRegion) => isCycle(pipeline, r, pipeline.edges) && !isCycle(pipeline, r, edges);
  const kept = (pipeline.loops ?? []).filter((r) => r.kind !== "bounded" || !isOpened(r));
  return [...kept, ...materializeMissingRegions(pipeline.nodes, edges, kept)];
}

/**
 * The edges and loops of `pipeline` once the loop `regionId` goes to `target` when
 * its laps run out, `null` to wait for the person. A new target takes the place of
 * the former one: the loop has one such edge at most. Answers `null` when nothing
 * changes, or when the target is refused.
 */
export function withOutOfLaps(
  pipeline: Graph,
  regionId: string,
  target: string | null,
  landing?: Landing,
): Required<Pick<EditorPipelineDef, "edges" | "loops">> | null {
  const loop = boundedLoop(pipeline, regionId);
  if (!loop) return null;
  const isLimit = isLimitOf(pipeline, loop);
  const former = pipeline.edges.filter(isLimit);
  if (target === null) {
    if (former.length === 0) return null;
    const edges = pipeline.edges.filter((e) => !isLimit(e));
    return { edges, loops: loopsOnceEdgesAre(pipeline, edges) };
  }
  if (former.length === 1 && former[0].target.node === target && !landing) return null;
  if (outOfLapsRefusal(pipeline, regionId, target)) return null;
  const source = limitSource(pipeline, loop, target);
  if (!source) return null;
  const edge = limitEdgeTo(pipeline, source, target, landing ?? {}, former[0]);
  const edges = former.length
    ? pipeline.edges.flatMap((e) => (e === former[0] ? [edge] : isLimit(e) ? [] : [e]))
    : [...pipeline.edges, edge];
  return { edges, loops: loopsOnceEdgesAre(pipeline, edges) };
}
