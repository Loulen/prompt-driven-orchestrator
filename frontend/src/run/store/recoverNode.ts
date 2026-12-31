import { showToast } from "../../shared/ui/toast";
import { recoverNode as sendRecover, type RecoverNodeResult } from "../api/commands";
import { causeOf } from "./relaunchNode";

/** Said when the daemon gives no reason: it reads no conversation of this harness. */
const NO_REASON = "no conversation can be resumed for this node";

/**
 * « Reopen » an interrupted node: recover its iteration `iter`, at the same
 * place. Its agent goes on with its conversation, without a word here; when a
 * new agent starts instead, a toast always says so, and why.
 */
export async function recoverNode(runId: string, nodeId: string, iter: number): Promise<RecoverNodeResult> {
  const result = await sendRecover(runId, nodeId, iter);
  if (result.mechanism === "restart_with_artifacts") {
    const reason = result.reason || NO_REASON;
    showToast({
      kind: "info",
      title: "Conversation not resumed",
      message: `A new agent starts: ${causeOf(reason)}`,
      detail: reason,
    });
  }
  return result;
}
