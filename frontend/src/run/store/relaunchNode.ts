import { showToast } from "../../shared/ui/toast";
import { retryNode, type RetryNodeResult } from "../api/nodes";

/** The cause of a daemon's `reason`, up to its first colon: what a toast's line holds. */
export function causeOf(reason: string): string {
  return reason.split(": ", 1)[0];
}

/**
 * Retry (or Relaunch) `nodeId`, the one call of every surface (node panel and
 * banners, canvas ▶, Ctrl+K palette). The Relaunch of a node whose Runner was
 * lost is its recover (CORE-528): when it could not resume the conversation,
 * the reason the daemon gives is said, never a silent fresh start. A toast
 * holds one line: its cause (the reason up to its first colon) shows, the
 * whole reason is its tooltip. `iter`: the item to replay (`retryItem.ts`).
 */
export async function relaunchNode(runId: string, nodeId: string, iter?: number): Promise<RetryNodeResult> {
  const result = await retryNode(runId, nodeId, iter);
  const reason = result?.reason;
  if (reason) {
    showToast({ kind: "info", title: "Conversation not resumed", message: causeOf(reason), detail: reason });
  }
  return result;
}
