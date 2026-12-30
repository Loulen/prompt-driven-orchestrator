/**
 * Which item a Retry replays on a node that runs once per item of a list
 * (CORE-644). Such a node has one lap per item, all at work side by side: the
 * Retry replays the item on screen and keeps the others. Any other node has
 * one lap at a time, and its Retry names none.
 */

import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { nodeIterationTimings } from "./iterationDuration";
import { iterationStatusOnShow } from "./nodeStatus";

/** Whether the Run fanned this node out, once per item of a list. */
export function runsPerItem(run: Pick<RunState, "collection_states"> | null | undefined, nodeId: string): boolean {
  return Object.values(run?.collection_states ?? {}).some((c) => c.entry === nodeId || c.members.includes(nodeId));
}

/** What a Retry names, and what its confirmation reads of the node. */
export interface RetriedItem {
  /** The item to replay; absent on a node that does not run once per item. */
  iter?: number;
  /** The status of what is replayed: the item's own, else the node's. */
  status: NodeStatus;
}

/** The Retry of the item on screen: the node bar's, and its failed banner's. */
export function shownItem(node: NodeState, perItem: boolean, shownIter: number): RetriedItem {
  if (!perItem) return { status: node.status };
  return { iter: shownIter, status: iterationStatusOnShow(node, shownIter) };
}

/**
 * The Reopen of the interrupted banner, which shows whatever item is on screen:
 * the item on screen when it is the interrupted one, else the first that is.
 */
export function interruptedItem(node: NodeState, perItem: boolean, shownIter: number): RetriedItem {
  const shown = shownItem(node, perItem, shownIter);
  if (!perItem || shown.status === "interrupted") return shown;
  const dead = nodeIterationTimings(node).find((lap) => lap.status === "interrupted");
  return dead ? { iter: dead.iter, status: dead.status } : shown;
}
