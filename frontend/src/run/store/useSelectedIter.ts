import { useCallback, useState } from "react";
import type { NodeState } from "../../shared/generated/NodeState";
import { useNodeLinkIter } from "./nodeLinkFocus";

/**
 * The iteration a node's panel shows: the one picked (IterSelector, search hit,
 * a link naming it), else the node's current one, the next ones included. A
 * pick belongs to its node, so another node's panel falls back to its own.
 * `followNode` drops the pick: a Retry starts the iteration to show (CORE-400),
 * a link naming no iteration aims at the current one.
 */
export function useSelectedIter(
  runId: string,
  node: Pick<NodeState, "node_id" | "iter" | "iterations">,
): { selectedIter: number; selectIter: (iter: number) => void; followNode: () => void } {
  const [picked, setPicked] = useState<{ nodeId: string; iter: number } | null>(null);
  const selectedIter = picked?.nodeId === node.node_id ? picked.iter : node.iter;
  const selectIter = useCallback((iter: number) => setPicked({ nodeId: node.node_id, iter }), [node.node_id]);
  const followNode = useCallback(() => setPicked(null), []);
  const followLink = useCallback((iter: number | null) => (iter === null ? followNode() : selectIter(iter)), [followNode, selectIter]);
  useNodeLinkIter(runId, node, followLink);
  return { selectedIter, selectIter, followNode };
}
