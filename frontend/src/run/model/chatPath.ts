import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EdgeInfo } from "../../shared/generated/EdgeInfo";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { deriveEdgeTrigger } from "../../lib/edgeTrigger";
import { conditionLabel } from "./conditionLabel";

/**
 * The Path of Mode Chat (CONTEXT.md « Chemin », CORE-463): around the current
 * node, the node before it and the exits it can take. Same data as the canvas's
 * edge detail: the Run's pipeline edges, the Run's state. Nothing new from the
 * daemon.
 */

export interface PathNode {
  id: string;
  name: string;
  /** `null` for Start and End, which have no status of their own. */
  status: NodeStatus | null;
}

export interface PathExit {
  /** Stable across polls: `source.port -> target.port`. */
  key: string;
  edge: EdgeDef;
  target: PathNode;
  /** The readable condition, shown on one line. */
  label: string;
  isElse: boolean;
  /** The edge's source already evaluated it and its target started. */
  taken: boolean;
  /** The exit the Run is most probably heading to (forward progress, not a loop-back). */
  likely: boolean;
  /** `2/5` on an exit that goes back to a node that already ran, when a loop caps it. */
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

function pathNode(run: RunState, id: string): PathNode {
  const def = run.node_defs.find((d) => d.id === id);
  if (def) {
    return { id, name: def.name || id, status: run.nodes[id]?.status ?? "pending" };
  }
  if (run.end_node?.id === id) return { id, name: "End", status: null };
  if (id === "start") return { id, name: "Start", status: null };
  return { id, name: id, status: run.nodes[id]?.status ?? null };
}

/** The loop counter a back-going exit shows, `current/max`, when the Run has an open loop. */
function loopCounter(run: RunState, current: string, target: PathNode): string | null {
  // A back edge: its target started before the current node did.
  const ran = run.nodes[target.id]?.started_at;
  const here = run.nodes[current]?.started_at;
  if (!ran || !here || Date.parse(ran) >= Date.parse(here)) return null;
  const open = Object.values(run.loop_states ?? {}).find((l) => !l.done);
  return open ? `${open.current_iter}/${open.max_iter}` : null;
}

export function chatPathOf(run: RunState, nodeId: string, edges: EdgeDef[]): ChatPath {
  const seen = new Set<string>();
  const previous: PathNode[] = [];
  for (const e of edges) {
    if (e.target.node !== nodeId || e.source.node === nodeId || seen.has(e.source.node)) continue;
    seen.add(e.source.node);
    previous.push(pathNode(run, e.source.node));
  }
  const node = run.nodes[nodeId];
  const live = node?.status === "running" || node?.status === "awaiting_user";
  const out = edges.filter((e) => e.source.node === nodeId);
  const exits: PathExit[] = out.map((edge) => {
    const target = pathNode(run, edge.target.node);
    const loop = loopCounter(run, nodeId, target);
    return {
      key: `${edge.source.node}.${edge.source.port ?? ""}->${edge.target.node}.${edge.target.port}`,
      edge,
      target,
      label: conditionLabel(edge.when, edge.else === true),
      isElse: edge.else === true,
      taken: deriveEdgeTrigger(run, edge)?.fired === true,
      likely: false,
      loop,
    };
  });
  if (live) {
    const forward = exits.find((x) => x.loop == null && !x.isElse && x.target.status !== "completed");
    if (forward) forward.likely = true;
  }
  return { previous, exits };
}
