import type { EdgeDef } from "../shared/generated/EdgeDef";
import type { EdgeInfo } from "../shared/generated/EdgeInfo";
import type { EdgeTriggerStatus } from "../pipeline/model/pipeline";
import type { NodeState } from "../shared/generated/NodeState";
import type { RunState } from "../shared/generated/RunState";
import { formatWhenPill } from "../pipeline/components/editEdgeDerivation";
import type { OperandReader } from "./conditionText";
import { emergentInputs, primaryPort } from "./edgePorts";
import { LIMIT_LABEL } from "./limitEdge";

/**
 * Projects an edge's runtime trigger status (ADR-0011, #147) from the run state.
 *
 * The daemon does not yet emit per-edge evaluation events, so this is a
 * best-effort projection: an edge is considered to have **fired** once its
 * source node has been evaluated (`completed`) and its target node has been
 * spawned since (left `pending`, not pruned, its last lap begun after the source
 * ended) — or, for End, once End received the port. `condition` is the edge's
 * own `when:` clause: the run state does not say which value the source gave.
 * `iter` and `evaluated_at` come from the source node. Returns null before the
 * source has been evaluated, or when there is no active run — the panel then
 * shows its empty state.
 *
 * This status is read ONLY by the edge detail panel; it is never rendered on
 * the canvas.
 */
export function deriveEdgeTrigger(
  runState: RunState | null | undefined,
  edge: EdgeDef,
  value?: OperandReader,
): EdgeTriggerStatus | null {
  if (!runState) return null;

  const source = runState.nodes[edge.source.node];
  if (!source || source.status !== "completed") return null;

  const fired = targetReached(runState, edge, source.completed_at);

  const runEdge = findRunEdge(runState.edges, edge);
  const whenClause = runEdge?.when_clause ?? edge.when ?? null;
  const condition = edge.limit
    ? LIMIT_LABEL
    : whenClause && typeof whenClause === "object"
      ? formatWhenPill(whenClause, value)
      : edge.else
        ? "else"
        : null;

  return {
    fired,
    condition,
    evaluated_at: source.completed_at,
    iter: source.iter,
  };
}

/**
 * Whether the edge's target took what it carries: a node left `pending`, unless
 * the Run pruned it because no edge into it fired (ADR-0082), or its last lap
 * began before the source ended, at `sourceEnded`: in a loop, the target of the
 * edge going back already ran. End, a marker with no node state, received a port
 * the edge lands on (its target port for one output, each port's own name for
 * several: CONTEXT.md, emergent inputs). A port the Run does not list reads fired
 * once the Run completed (CORE-232: an edge into End always read « not fired »).
 */
function targetReached(runState: RunState, edge: EdgeDef, sourceEnded: string | null): boolean {
  const end = runState.end_node;
  if (end && end.id === edge.target.node) {
    const inputs = new Set(emergentInputs(edge).map((i) => i.input));
    const ports = end.ports.filter((p) => inputs.has(p.port_name));
    if (ports.length === 0) return runState.status === "completed";
    return ports.some((p) => p.status === "received" || p.fired_at != null);
  }
  const target = runState.nodes[edge.target.node];
  if (!target || target.status === "pending" || target.pruned) return false;
  const began = lastLapBegan(target);
  return !began || !sourceEnded || Date.parse(began) >= Date.parse(sourceEnded);
}

/**
 * When the last lap of `node` began, or was settled without starting (marked
 * done while it waited for a place). `null` when that lap has not begun: the
 * node's own `started_at` is then the lap before's.
 */
function lastLapBegan(node: NodeState): string | null {
  if (node.status === "waiting") return null;
  const lap = node.iterations?.find((it) => it.iter === node.iter);
  return lap?.started_at ?? lap?.completed_at ?? null;
}

function findRunEdge(edges: EdgeInfo[], edge: EdgeDef): EdgeInfo | undefined {
  return edges.find(
    (e) =>
      e.source_node === edge.source.node &&
      e.source_port === primaryPort(edge.source) &&
      e.target_node === edge.target.node &&
      e.target_port === edge.target.port,
  );
}
