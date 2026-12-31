/**
 * The items of a collection, seen from its one node (CORE-676). They work side
 * by side, one lap each; the node speaks for one of them: the first that asked a
 * question, else one at work. The panel shows the item on screen for itself.
 */

import type { IterationInfo } from "../../shared/generated/IterationInfo";
import type { NodeState } from "../../shared/generated/NodeState";

type NodeLaps = Pick<NodeState, "iter"> & Partial<Pick<NodeState, "iterations">>;

function lapAtWork(node: NodeLaps, iter: number): IterationInfo | undefined {
  return node.iterations?.find((lap) => lap.iter === iter && (lap.status === "running" || lap.status === "awaiting_user"));
}

/** Whether lap `iter` of `node` holds a session, whichever lap its node speaks for. */
export function isLapAtWork(node: NodeLaps, iter: number): boolean {
  return lapAtWork(node, iter) !== undefined;
}

/**
 * `node` as its lap `iter` lives it: an item at work that the node does not
 * speak for has its own status and its own wait. Any other lap reads the node.
 */
export function nodeOnShow(node: NodeState, iter: number): NodeState {
  const lap = iter === node.iter ? undefined : lapAtWork(node, iter);
  if (!lap) return node;
  // As many others wait beside it as beside the item its node speaks for.
  const others = node.awaiting?.others_waiting;
  const awaiting = lap.awaiting && { ...lap.awaiting, item: iter, ...(others ? { others_waiting: others } : {}) };
  return { ...node, iter, status: lap.status, started_at: lap.started_at, awaiting };
}

/** The item its node waits for, when it is not the one on screen, `iter`. */
export function itemAskingElsewhere(node: NodeState, iter: number): number | null {
  const item = node.status === "awaiting_user" ? node.awaiting?.item : undefined;
  return item == null || item === iter ? null : item;
}

/** « 1 more item waits », or `null` when the item asks alone. */
export function othersWaitingLabel(others: number | null | undefined): string | null {
  if (!others) return null;
  return others === 1 ? "1 more item waits" : `${others} more items wait`;
}
