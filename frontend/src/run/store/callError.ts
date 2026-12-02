import { ApiError } from "../../shared/http/client";
import { deliveryFailureOf, type CallFailure } from "../model/nodeStatus";

/**
 * A call (Approve, Auto-approve) that produced no verdict. `failure` says the
 * daemon answered that the node's delivery failed (its push, CORE-405); absent,
 * the daemon was not reached.
 */
export type CallError = { kind: "error"; message: string; failure?: CallFailure };

/** The verdict of a call that threw: its message, and the delivery failure it reports. */
export function callError(e: unknown): CallError {
  const message = e instanceof Error ? e.message : String(e);
  const slug = e instanceof ApiError ? (e.body as { error?: unknown } | null | undefined)?.error : undefined;
  return slug === "delivery_failed"
    ? { kind: "error", message, failure: deliveryFailureOf(message) }
    : { kind: "error", message };
}
