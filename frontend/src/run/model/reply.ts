// The Réponse (CONTEXT.md, CORE-365): when a node's panel offers it, whether
// the agent waits for it, and what its status line says.

import type { NodeState } from "../../shared/generated/NodeState";

/** What became of the last Réponse sent from this box. */
export type ReplyOutcome =
  | { kind: "idle" }
  | { kind: "sent"; pilotElsewhere: boolean }
  | { kind: "refused"; message: string };

export const REPLY_SENT = "Sent — the agent reads it as soon as it finishes what it is doing.";
export const REPLY_SENT_SPECTATOR = "Sent as you — the terminal stays with whoever has control.";

/** The send icon's tooltip in the Mode Chat's line: its key, then the line break's (CORE-488). */
export const LINE_SEND_HINT = "New line · Shift+Enter";

/** A refused Réponse in the Mode Chat's line: the daemon's words, and the text stays (CORE-488). */
export function notSent(message: string): string {
  return `Not sent: ${message.replace(/[.\s]+$/, "")}. Your text is kept.`;
}

/** The status line under the box: empty until a Réponse is sent or refused. */
export function replyStatus(outcome: ReplyOutcome): string {
  switch (outcome.kind) {
    case "idle":
      return "";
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

/** The answers the agent proposes with its wait (`pdo wait-user --option … [--multi]`, CORE-367). */
export interface ProposedAnswers {
  options: string[];
  /** The user may pick several, sent together. */
  multi: boolean;
  /** When the wait was declared: a new wait starts with nothing checked. */
  since: string;
}

/**
 * The answers the panel offers above the Réponse box: those of the wait the
 * node shows, while it awaits on its agent's declaration — `null` otherwise
 * (no option, another cause, a wait lifted).
 */
export function proposedAnswers(node: Pick<NodeState, "status" | "awaiting">): ProposedAnswers | null {
  const awaiting = node.awaiting;
  if (node.status !== "awaiting_user" || awaiting?.cause !== "declared") return null;
  const options = awaiting.options ?? [];
  return options.length > 0 ? { options, multi: awaiting.multi === true, since: awaiting.since } : null;
}

/**
 * The Réponse that carries the picked options: in the order the agent proposed
 * them, joined by « , » (what `pdo wait-user --multi`'s help tells the agent).
 */
export function pickedReply(options: string[], picked: ReadonlySet<string>): string {
  return options.filter((option) => picked.has(option)).join(", ");
}

/** The label of the button that sends the checked options. */
export function sendPickedLabel(count: number): string {
  return count === 0 ? "Send selection" : `Send ${count} selected`;
}

/** Why « Send selection » is greyed while nothing is checked (ADR-0099). */
export const PICK_EMPTY_REASON = "Check at least one answer first";

/** A key press in the Réponse box, as far as sending goes. */
export interface ReplyKey {
  key: string;
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  /** An input method is composing (the Enter confirms a character, it sends nothing). */
  isComposing: boolean;
}

/**
 * Whether the key sends the Réponse. Ctrl/⌘+Enter always does. In the Mode
 * Chat's line (`enterSends`, CORE-482), Enter alone sends and Shift+Enter is a
 * line break; elsewhere Enter is a line break.
 */
export function sendsReply(k: ReplyKey, enterSends: boolean): boolean {
  if (k.key !== "Enter" || k.isComposing) return false;
  if (k.ctrlKey || k.metaKey) return true;
  return enterSends && !k.shiftKey;
}
