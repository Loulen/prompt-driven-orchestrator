// The Réponse (CONTEXT.md, CORE-365): when a node's panel offers it, whether
// the agent waits for it, and what its status line says.

import type { NodeState } from "../../shared/generated/NodeState";

/** What became of the last Réponse sent from this box. */
export type ReplyOutcome =
  | { kind: "idle" }
  | { kind: "sent"; pilotElsewhere: boolean }
  | { kind: "refused"; message: string };

export const REPLY_HINT = "Ctrl+Enter to send. The agent receives it as your message.";
export const REPLY_SENT = "Sent — the agent reads it as soon as it finishes what it is doing.";
export const REPLY_SENT_SPECTATOR = "Sent as you — the terminal stays with whoever has control.";

/** The status line under the box. */
export function replyStatus(outcome: ReplyOutcome): string {
  switch (outcome.kind) {
    case "idle":
      return REPLY_HINT;
    case "sent":
      return outcome.pilotElsewhere ? REPLY_SENT_SPECTATOR : REPLY_SENT;
    case "refused":
      return outcome.message;
  }
}

/**
 * Whether the panel offers the Réponse: on the node's current iteration while
 * its session lives (`live`: `running` / `awaiting_user`, the Run not
 * archived), never on an older iteration, an ended session, nor a `script`
 * node (no agent).
 */
export function replyOffered({
  node,
  iter,
  live,
  isScript,
}: {
  node: Pick<NodeState, "iter">;
  /** The iteration on screen. */
  iter: number;
  live: boolean;
  isScript: boolean;
}): boolean {
  return live && !isScript && iter === node.iter;
}

/** The agent waits for the user's answer (a declared wait, a turn end): the box turns to « Answer ». */
export function replyAwaited(node: Pick<NodeState, "status" | "awaiting">): boolean {
  const cause = node.awaiting?.cause;
  return node.status === "awaiting_user" && (cause === "declared" || cause === "turn_ended");
}
