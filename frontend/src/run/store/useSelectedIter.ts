import { useCallback, useState } from "react";
import type { NodeState } from "../../shared/generated/NodeState";
import { useNodeLinkIter } from "./nodeLinkFocus";

/**
 * The iteration a node's panel shows: the one picked (IterSelector, search hit,
 * a link naming it), else the node's current one, the next ones included. A
 * pick belongs to its node, so another node's panel falls back to its own.
 * `showIter` picks the iteration a Retry or a link names; naming none, it drops
 * the pick: a Retry starts the iteration to show (CORE-400), a link aims at the
 * current one.
 */
export function useSelectedIter(
  runId: string,
  node: Pick<NodeState, "node_id" | "iter" | "iterations">,
): { selectedIter: number; selectIter: (iter: number) => void; showIter: (iter?: number | null) => void } {
  const [picked, setPicked] = useState<{ nodeId: string; iter: number } | null>(null);
  const selectedIter = picked?.nodeId === node.node_id ? picked.iter : node.iter;
  const selectIter = useCallback((iter: number) => setPicked({ nodeId: node.node_id, iter }), [node.node_id]);
  const showIter = useCallback((iter?: number | null) => (iter == null ? setPicked(null) : selectIter(iter)), [selectIter]);
  useNodeLinkIter(runId, node, showIter);
  return { selectedIter, selectIter, showIter };
}
