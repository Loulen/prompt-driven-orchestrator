import { toast } from "../../shared/ui/kit";
import { retryNode, type RetryNodeResult } from "../api/nodes";

/**
 * Retry (or Relaunch) `nodeId`, the one call of every surface (node panel and
 * banners, canvas ▶, Ctrl+K palette). The Relaunch of a node whose Runner was
 * lost is its recover (CORE-528): when it could not resume the conversation,
 * the reason the daemon gives is said, never a silent fresh start.
 */
export async function relaunchNode(runId: string, nodeId: string): Promise<RetryNodeResult> {
  const result = await retryNode(runId, nodeId);
  if (result?.reason) toast(result.reason, "info", { title: "Conversation not resumed" });
  return result;
}
