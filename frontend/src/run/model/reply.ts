// The Réponse (CONTEXT.md, CORE-365): when a node's panel offers it, whether
// the agent waits for it, and what its status line says.

import type { NodeState } from "../../shared/generated/NodeState";
import type { SetAsideResume } from "../../shared/generated/SetAsideResume";

/** What became of the last Réponse sent from this box. */
export type ReplyOutcome =
  | { kind: "idle" }
  | { kind: "sent"; pilotElsewhere: boolean }
  /** Sent to a node set aside (ADR-0133): kept, and the Reprise it asked for. */
  | { kind: "kept"; resume: SetAsideResume }
  | { kind: "refused"; message: string };

export const REPLY_SENT = "Sent — the agent reads it as soon as it finishes what it is doing.";
export const REPLY_SENT_SPECTATOR = "Sent as you — the terminal stays with whoever has control.";

/** The status line under the box: empty until a Réponse is sent or refused. */
export function replyStatus(outcome: ReplyOutcome): string {
  switch (outcome.kind) {
    case "idle":
      return "";
    case "sent":
      return outcome.pilotElsewhere ? REPLY_SENT_SPECTATOR : REPLY_SENT;
    case "kept":
      return keptStatus(outcome.resume);
    case "refused":
      return outcome.message;
  }
}

/**
 * The status line of an answer to a node set aside: where the Reprise it
 * asked for stands; a refused Reprise says why, the answer kept all the same.
 */
export function keptStatus(resume: SetAsideResume): string {
  if (resume.refusal) return `Kept · ${resume.refusal}`;
  if (resume.phase === "resuming") {
    return `Sent · it resumes on ${resume.runner_name ?? "a Runner"}, the answer follows`;
  }
  return "Kept · delivered when it resumes";
}

/** What a sent Réponse became, from the daemon's answer. */
export function sentOutcome(replied: { pilot_elsewhere: boolean; set_aside?: SetAsideResume }): ReplyOutcome {
  return replied.set_aside ? { kind: "kept", resume: replied.set_aside } : { kind: "sent", pilotElsewhere: replied.pilot_elsewhere };
}

/**
 * Whether the panel offers the Réponse: on the node's current iteration while
 * its session lives (`live`: `running` / `awaiting_user`, the Run not
 * archived) or while its Run is set aside (ADR-0133: the answer is kept and
 * resumes it), never on an older iteration, an ended session, nor a `script`
 * node (no agent).
 */
export function replyOffered({
  node,
  iter,
  live,
  isScript,
}: {
  node: Pick<NodeState, "iter" | "set_aside">;
  /** The iteration on screen. */
  iter: number;
  live: boolean;
  isScript: boolean;
}): boolean {
  return (live || node.set_aside === true) && !isScript && iter === node.iter;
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
