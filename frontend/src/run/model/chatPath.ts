import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EdgeInfo } from "../../shared/generated/EdgeInfo";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { LoopStateInfo } from "../../shared/generated/LoopStateInfo";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import type { EdgeBranches } from "../../shared/generated/EdgeBranches";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { RunBranches } from "../../shared/generated/RunBranches";
import { branchesOfEdges, lapOf } from "./branches";
import { conditionLabel } from "./conditionLabel";
import { wasReached } from "./lastRan";
import { LIMIT_LABEL } from "../../lib/limitEdge";
import { regionLapText } from "../../pipeline/model/loopRegionLap";
import type { OperandReader } from "../../lib/conditionText";
import { resolveOperand, runVariableLookup, type WithVariables } from "../../pipeline/model/runVariables";

/** The pipeline's declared variables (the open Run tab's), whose defaults a Run leaves out. */
export type PipelineVariables = WithVariables["variables"];

/** What a condition's operand shows on `run`: the value of its `$var` (CORE-624). */
export function runOperandReader(run: RunState, variables: PipelineVariables | undefined): OperandReader {
  const lookup = runVariableLookup({ variables }, run);
  return (operand) => resolveOperand(operand, lookup);
}

/**
 * The Path of Mode Chat (CONTEXT.md « Chemin », CORE-463): around the current
 * node, the node before it and the exits it can take. Same data as the canvas and
 * its edge detail: the Run's pipeline edges, the Run's state, the branches it took.
 */

export interface PathNode {
  id: string;
  name: string;
  /** `null` for End, and for Start before the Run starts: they have no status of their own. */
  status: NodeStatus | null;
}

export interface PathExit {
  /** Stable across polls: its rank among the exits, two of which may share their ends. */
  key: string;
  edge: EdgeDef;
  target: PathNode;
  /** The readable condition, shown on one line. */
  label: string;
  isElse: boolean;
  /** Followed when its loop asks for one more lap and has none left. */
  isLimit: boolean;
  /** What the Run did with it at the iteration read, the latest one by default; `null` until known. */
  answer: LapBranch | null;
  taken: boolean;
  /** `2/5` on an exit that goes back to a node that already ran (the current one included), when a loop caps it. */
  loop: string | null;
}

export interface ChatPath {
  previous: PathNode[];
  exits: PathExit[];
}

/** The edges the daemon snapshot carries, as far as they go (no `else`, no ports list). */
export function edgesOfRunState(run: RunState): EdgeDef[] {
  return run.edges.map((e: EdgeInfo) => ({
    source: { node: e.source_node, port: e.source_port },
    target: { node: e.target_node, port: e.target_port },
    ...(e.when_clause ? { when: e.when_clause } : {}),
  })) as EdgeDef[];
}

function started(run: RunState): boolean {
  return Object.entries(run.nodes).some(([id, n]) => id !== "start" && n.status !== "pending");
}

function pathNode(run: RunState, id: string): PathNode {
  const def = run.node_defs.find((d) => d.id === id);
  // Start has no status of its own: a Run that has a node going is past it.
  if (id === "start" || def?.node_type === "start") {
    return { id, name: def?.name || "Start", status: started(run) ? "completed" : null };
  }
  if (def) {
    return { id, name: def.name || id, status: run.nodes[id]?.status ?? "pending" };
  }
  if (run.end_node?.id === id) return { id, name: "End", status: null };
  return { id, name: id, status: run.nodes[id]?.status ?? null };
}

/**
 * The lap of the open loop the current node runs in, `current/max`: the region
 * holding it, when the pipeline's regions are known; else the only loop open in
 * the Run. Never another loop's counter. Before the daemon tracks the loop (its
 * first lap), the bounded region's own lap, as the canvas reads it (CORE-484).
 */
function ownLap(
  run: RunState,
  current: string,
  loops: readonly LoopRegion[] | undefined,
  variables?: PipelineVariables,
): string | null {
  const states = Object.entries(run.loop_states ?? {});
  const lap = (l: LoopStateInfo) => `${l.current_iter}/${l.max_iter}`;
  const open = states.filter(([, l]) => !l.done);
  if (!loops) return open.length === 1 ? lap(open[0][1]) : null;
  const mine = loops.filter((r) => r.members.includes(current));
  const ids = new Set(mine.map((r) => r.id));
  const tracked = open.find(([id, l]) => ids.has(id) || ids.has(l.loop_node_id));
  if (tracked) return lap(tracked[1]);
  const untracked = mine.find(
    (r) => r.kind === "bounded" && !states.some(([id, l]) => id === r.id || l.loop_node_id === r.id),
  );
  return untracked ? regionLapText(untracked, run, { variables }) : null;
}

/** The loop counter a back-going exit shows, `current/max`, when the current node's loop is open. */
function loopCounter(
  run: RunState,
  current: string,
  target: PathNode,
  loops: readonly LoopRegion[] | undefined,
  variables: PipelineVariables | undefined,
): string | null {
  // A back edge: onto the current node itself, or to a node that started before it did.
  if (target.id !== current) {
    const ran = run.nodes[target.id]?.started_at;
    const here = run.nodes[current]?.started_at;
    if (!ran || !here || Date.parse(ran) >= Date.parse(here)) return null;
  }
  return ownLap(run, current, loops, variables);
}

/** Whether `source` led on by an edge: the daemon says it was taken, or does not say, and the node was not skipped. */
function ledOn(run: RunState, source: string, answer: EdgeBranches | null): boolean {
  if (answer?.laps.some((l) => l.outcome === "taken")) return true;
  const untaken = !!answer?.laps.length && answer.laps.every((l) => l.outcome === "not_taken");
  return !untaken && run.nodes[source]?.status !== "skipped";
}

/**
 * `loops`: the pipeline's regions, which tell the current node's loop apart;
 * `variables`: its declared variables, whose defaults the conditions and the
 * loop bounds read (both the open Run tab's); `branches`: what the Run took;
 * `iter`: the iteration read, the node's latest without it; `settled`: the
 * node is the last that ran, so its previous nodes are those that led to it,
 * by the branches taken.
 */
export function chatPathOf(
  run: RunState,
  nodeId: string,
  edges: EdgeDef[],
  loops?: readonly LoopRegion[],
  variables?: PipelineVariables,
  { branches = null, iter, settled = false }: { branches?: RunBranches | null; iter?: number; settled?: boolean } = {},
): ChatPath {
  const answers = branchesOfEdges(edges, branches);
  const seen = new Set<string>();
  const previous: PathNode[] = [];
  for (const [i, e] of edges.entries()) {
    if (e.target.node !== nodeId || e.source.node === nodeId || seen.has(e.source.node)) continue;
    if (settled && !ledOn(run, e.source.node, answers[i])) continue;
    seen.add(e.source.node);
    previous.push(pathNode(run, e.source.node));
  }
  // Once the node ran, a source that never did is not what led to it: the source of a loop's back
  // edge on the first lap, an untaken branch. A node not reached yet keeps them all (a join waits
  // on each). « Ran » counts a skipped or stale node: it was reached (`wasReached`).
  const reached = !!run.nodes[nodeId] && run.nodes[nodeId].status !== "pending";
  const shown = reached ? previous.filter((p) => p.status === null || p.status === "completed" || wasReached(run.nodes[p.id])) : previous;
  const out: [EdgeDef, EdgeBranches | null][] = edges.flatMap((e, i) => (e.source.node === nodeId ? [[e, answers[i]]] : []));
  const value = runOperandReader(run, variables);
  const exits: PathExit[] = out.map(([edge, branch], i) => {
    const target = pathNode(run, edge.target.node);
    const loop = loopCounter(run, nodeId, target, loops, variables);
    const answer = lapOf(branch, iter);
    return {
      key: `${nodeId}#${i}`,
      edge,
      target,
      label: edge.limit === true ? LIMIT_LABEL : conditionLabel(edge.when, edge.else === true, value),
      isElse: edge.else === true && edge.limit !== true,
      isLimit: edge.limit === true,
      answer,
      taken: answer?.outcome === "taken",
      loop,
    };
  });
  return { previous: shown, exits };
}

/** The counter of the current node, shown in the head of the thread and on its Path card. */
export interface NodeCounter {
  label: string;
  title: string;
}

/** The last lap of the closed loop holding `current` (a finished Run's), `current/max`; `null` when none. */
function closedLap(run: RunState, current: string, loops: readonly LoopRegion[]): string | null {
  const ids = new Set(loops.filter((r) => r.members.includes(current)).map((r) => r.id));
  const closed = Object.entries(run.loop_states ?? {}).find(([id, l]) => l.done && (ids.has(id) || ids.has(l.loop_node_id)));
  return closed ? `${closed[1].current_iter}/${closed[1].max_iter}` : null;
}

/**
 * The last iteration a node ran: the denominator of its « 3/3 ». Not how many
 * it ran: a loop member runs its region's lap and skips the laps its gate did
 * not reach (CORE-512), so a count would read « 3/2 ».
 */
export function lastIter(iterations: readonly { iter: number }[]): number {
  return iterations.reduce((max, it) => Math.max(max, it.iter), 0);
}

/**
 * One counter for the node read, wherever it shows: the loop's lap (`2/5`, the
 * one its loop card carries) when the node runs in a loop (its Path goes back
 * in one, or the pipeline's regions hold it, open or closed), else its
 * iteration out of the ones it ran (`2/3`); `null` on a first and only run.
 * `iter`: an iteration of the node read in the thread (CORE-489), counted on
 * the same denominator.
 */
export function nodeCounter(
  run: RunState,
  nodeId: string,
  path: ChatPath,
  { iter, loops, variables }: { iter?: number; loops?: readonly LoopRegion[]; variables?: PipelineVariables } = {},
): NodeCounter | null {
  const state = run.nodes[nodeId];
  const past = iter !== undefined && state !== undefined && iter !== state.iter;
  const loop = path.exits.find((x) => x.loop)?.loop ?? (loops ? (ownLap(run, nodeId, loops, variables) ?? closedLap(run, nodeId, loops)) : null);
  if (loop) {
    const [lap, max] = loop.split("/");
    const shown = past ? String(iter) : lap;
    return { label: `${shown}/${max}`, title: `Lap ${shown} of ${max} of the loop` };
  }
  if (!state || (state.iterations?.length ?? 0) <= 1) return null;
  const iterations = lastIter(state.iterations ?? []);
  const shown = past ? iter : state.iter;
  return { label: `${shown}/${iterations}`, title: `Iteration ${shown} of ${iterations}` };
}
