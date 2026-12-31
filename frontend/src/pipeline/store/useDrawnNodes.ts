import { useEffect, type Dispatch, type SetStateAction } from "react";
import type { Node } from "@xyflow/react";

/** What decides which handles a card grows (EditNode, NodeRimHandles). */
function handlesKey(node: Node): string {
  const { nodeType, inputs, outputs } = node.data as {
    nodeType?: string;
    inputs?: { name: string }[];
    outputs?: unknown[];
  };
  return JSON.stringify([node.type, nodeType, inputs?.[0]?.name, (outputs?.length ?? 0) > 0]);
}

/**
 * The cards derived anew, each with the size React Flow measured on the card
 * already drawn. Without it React Flow hides the card until it measures it
 * again, and a click in that gap falls on the background (CORE-710). Only
 * `measured` is copied: the rest comes from the new state, and a card still
 * grows with its content. A card whose handles changed is left to be measured
 * again: React Flow reads the handles' places only then.
 */
export function keepMeasured(next: Node[], drawn: Node[]): Node[] {
  const before = new Map(drawn.map((n) => [n.id, n]));
  return next.map((node) => {
    const old = before.get(node.id);
    return old?.measured && handlesKey(old) === handlesKey(node) ? { ...node, measured: old.measured } : node;
  });
}

/** Draws the derived cards on the canvas, in place of the ones it shows. */
export function useDrawnNodes(derived: Node[], setNodes: Dispatch<SetStateAction<Node[]>>) {
  useEffect(() => {
    setNodes((drawn) => keepMeasured(derived, drawn));
  }, [derived, setNodes]);
}
