/**
 * A native question in the Mode Conversation (CONTEXT.md « Question native »,
 * CORE-366): where its card stands, and what a person's picks send. Pure: no
 * store, no request.
 */

import type { NativeAnswer } from "../../shared/generated/NativeAnswer";
import type { NativeQuestionItem } from "../../shared/generated/NativeQuestionItem";
import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptToolStatus } from "../../shared/generated/TranscriptToolStatus";

/**
 * What a question card shows:
 * - `open`: the dialog waits and PDO's hook holds the wait — the card answers it;
 * - `terminal`: the dialog waits but no wait of PDO holds it — answer it in the terminal;
 * - `answered`: the answers, read-only (given here or at the terminal);
 * - `closed`: the dialog closed without an answer (cancelled, or the session ended);
 * - `set_aside`: the dialog waits in a session stopped with its Run (ADR-0133) —
 *   nothing to type keys into: read-only, the Réponse box answers and resumes it.
 */
export type QuestionCardState = "open" | "terminal" | "answered" | "closed" | "set_aside";

export function questionCardState(
  call: { status: TranscriptToolStatus; answered: boolean },
  node: Pick<NodeState, "status" | "iter" | "awaiting" | "set_aside"> | undefined,
  selectedIter: number,
  live: boolean,
): QuestionCardState {
  if (call.answered) return "answered";
  if (call.status === "pending" && node?.set_aside === true && node.iter === selectedIter) return "set_aside";
  if (call.status !== "pending" || !live || !node || node.iter !== selectedIter) return "closed";
  // The hook leaves the wait for a secret in place: the question can be answered all the same.
  const held = node.status === "awaiting_user" && HELD_CAUSES.has(node.awaiting?.cause ?? "declared");
  return held ? "open" : "terminal";
}

/** The waits under which PDO answers a native question on screen. */
const HELD_CAUSES: ReadonlySet<string> = new Set(["declared", "secret_requested"]);

/** A person's picks on one question: the options checked, the text of « Other ». */
export interface QuestionPick {
  choices: number[];
  other: string;
}

export const NO_PICK: QuestionPick = { choices: [], other: "" };

/**
 * `pick` after a click on option `option` of `question`: a single choice
 * takes it alone (and drops the text, one answer only), a multiple choice
 * toggles it.
 */
export function clickOption(question: NativeQuestionItem, pick: QuestionPick, option: number): QuestionPick {
  if (!question.multi_select) return { choices: [option], other: "" };
  const choices = pick.choices.includes(option)
    ? pick.choices.filter((c) => c !== option)
    : [...pick.choices, option].sort((a, b) => a - b);
  return { ...pick, choices };
}

/** `pick` once « Other » reads `text`: on a single choice, the text replaces the option. */
export function typeOther(question: NativeQuestionItem, pick: QuestionPick, text: string): QuestionPick {
  if (!question.multi_select && text.trim() !== "") return { choices: [], other: text };
  return { ...pick, other: text };
}

/** What « Submit answers » sends, or `null` while a question has no answer. */
export function nativeAnswers(questions: readonly NativeQuestionItem[], picks: readonly QuestionPick[]): NativeAnswer[] | null {
  const answers = questions.map((_, i) => {
    const pick = picks[i] ?? NO_PICK;
    const other = pick.other.trim();
    return other ? { choices: pick.choices, other } : { choices: pick.choices };
  });
  return answers.every((a) => a.choices.length > 0 || a.other) ? answers : null;
}

/**
 * The preview the card shows under `question` (claude's `preview`, the table or
 * mockup the dialog shows beside its focused option), or `null`: the one of
 * option `chosen` when the person picked one, else the first option's, as the
 * dialog opens on its first option (none when that option has none).
 */
export function shownPreview(question: NativeQuestionItem, chosen?: number): string | null {
  return question.options[chosen ?? 0]?.preview ?? null;
}

/**
 * Whether `question` takes an answer of one's own (« Other »): not a single
 * choice whose options carry a preview, which the dialog draws beside them with
 * no field to type in (only a note on an option). A multiple choice ignores
 * previews.
 */
export function takesOwnAnswer(question: NativeQuestionItem): boolean {
  return question.multi_select || !question.options.some((o) => o.preview);
}

/** The preview of the option `answer` names, or `null` (an answer of one's own, or none). */
export function answeredPreview(question: NativeQuestionItem, answer: string | undefined): string | null {
  const chosen = question.options.findIndex((o) => o.label === answer);
  return chosen < 0 ? null : shownPreview(question, chosen);
}
