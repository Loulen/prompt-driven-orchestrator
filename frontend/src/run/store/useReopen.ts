import { useCallback, useRef } from "react";
import type { NodeState } from "../../shared/generated/NodeState";
import { reopensByRetry } from "../model/nodeStatus";
import type { RetriedItem } from "../model/retryItem";
import { recoverNode } from "./recoverNode";

/**
 * The button of the interrupted banner, on `item`: « Reopen » recovers the
 * iteration (CORE-763), which destroys nothing, so it asks nothing first. A
 * click while one is under way is ignored. « Relaunch » on a lost Runner and
 * the « Reopen » of a script stay a Retry (`reopensByRetry`).
 */
export function useReopen(
  runId: string,
  node: NodeState,
  item: RetriedItem,
  isScript: boolean,
  { askRetry, onStart, onRefused, onStarted }: {
    askRetry: (item: RetriedItem) => Promise<void>;
    onStart: () => void;
    onRefused: (error: unknown) => void;
    onStarted?: (iter?: number) => void;
  },
): () => Promise<void> {
  const pending = useRef(false);
  const byRetry = reopensByRetry(node, isScript);
  return useCallback(async () => {
    if (byRetry) return askRetry(item);
    if (pending.current) return;
    pending.current = true;
    onStart();
    try {
      await recoverNode(runId, node.node_id, item.iter ?? node.iter);
      onStarted?.(item.iter);
    } catch (e) {
      onRefused(e);
    } finally {
      pending.current = false;
    }
  }, [byRetry, askRetry, item, onStart, runId, node.node_id, node.iter, onStarted, onRefused]);
}
