// The Réponse (CONTEXT.md, CORE-365): when a node's panel offers it, whether
// the agent waits for it, and what its status line says.

import type { NodeState } from "../../shared/generated/NodeState";
import type { SetAsideResume } from "../../shared/generated/SetAsideResume";

/**
 * What became of the last Réponse sent from this box. A Réponse sent leaves
 * silently, in the Mode Chat as in the Mode Canvas: its bubble in the
 * conversation is the receipt (CORE-488). Sent to a node set aside
 * (ADR-0133), it is kept, and the line says where its Reprise stands.
 * Refused while a dialog of the harness holds the screen (CORE-630): the
 * line says so and offers the terminal.
 */
export type ReplyOutcome =
  | { kind: "idle" }
  | { kind: "sent"; pilotElsewhere: boolean }
  | { kind: "kept"; resume: SetAsideResume }
  | { kind: "refused"; message: string }
  | { kind: "dialog" };

/** The reason the route names when a dialog of the harness holds the screen (CORE-630). */
export const HARNESS_DIALOG = "harness_dialog_on_screen";

/** The refusal's lead, in bold, then what to do. */
export const DIALOG_LEAD = "Not sent: the agent's terminal shows a dialog.";
export const DIALOG_DETAIL =
  "A permission request waits there: answer it in the terminal, then send again. Your text is kept.";

/** What a refused Réponse says: the dialog on screen by its reason, any other in the daemon's words. */
export function refusedOutcome(body: unknown, message: string): ReplyOutcome {
  const reason = (body as { error?: unknown } | null | undefined)?.error;
  return reason === HARNESS_DIALOG ? { kind: "dialog" } : { kind: "refused", message };
}

/** The send button's tooltip: its key, then the line break's (CORE-488). */
export const SEND_HINT = "New line · Shift+Enter";

/** A refused Réponse: the daemon's words, and the text stays (CORE-488). */
export function notSent(message: string): string {
  return `Not sent: ${message.replace(/[.\s]+$/, "")}. Your text is kept.`;
}

/** The alert of the box: empty unless the last Réponse was refused. */
export function replyStatus(outcome: ReplyOutcome): string {
  switch (outcome.kind) {
    case "idle":
    case "sent":
      return "";
    case "kept":
      return keptStatus(outcome.resume);
    case "refused":
      return notSent(outcome.message);
    case "dialog":
      return `${DIALOG_LEAD} ${DIALOG_DETAIL}`;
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
 * Whether the key sends the Réponse: Enter, or Ctrl/⌘+Enter, in every box
 * (the Mode Chat's line as the Mode Canvas's, CORE-482, CORE-488);
 * Shift+Enter is a line break.
 */
export function sendsReply(k: ReplyKey): boolean {
  if (k.key !== "Enter" || k.isComposing) return false;
  return k.ctrlKey || k.metaKey || !k.shiftKey;
}
