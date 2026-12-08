// The Brouillon across the Mode Chat's terminal (CORE-488): what the person is
// told, in one line, when PDO types the Brouillon into the agent's input on
// opening the terminal, or takes the input back on closing it.

import { ApiError, apiErrorMessage } from "../../shared/http/client";
import { brandName } from "../../shared/ui/brand/brand";

/** The draft went into the agent's input. */
export const DRAFT_IN_TERMINAL = "Your draft is in the agent's input, not sent";

/** The stable reason of a refused gesture on the agent's input, `null` when it is not one. */
export function inputRefusal(cause: unknown): string | null {
  if (!(cause instanceof ApiError)) return null;
  const error = (cause.body as { error?: unknown } | null)?.error;
  return typeof error === "string" ? error : null;
}

/** Why the Brouillon stayed in the Réponse box when the terminal opened. */
export function draftKeptMessage(cause: unknown): string {
  switch (inputRefusal(cause)) {
    case "not_pilot":
      return "Someone else has the terminal: your draft stays in the reply box";
    case "input_not_supported":
      return `${brandName()} cannot type into this harness's input: your draft stays in the reply box`;
    case "input_unreadable":
      return "The terminal shows no input right now: your draft stays in the reply box";
    default:
      return `Your draft stays in the reply box: ${causeText(cause)}`;
  }
}

/** Why what the agent's input holds stayed in the terminal when it closed. */
export function inputKeptMessage(cause: unknown): string {
  switch (inputRefusal(cause)) {
    case "not_pilot":
      return "Someone else has the terminal: its input stays there";
    case "input_not_supported":
      return `${brandName()} cannot read this harness's input: your text stays in the terminal`;
    case "input_unreadable":
      return "The terminal shows no input right now: your text stays there";
    default:
      return `Your text stays in the terminal: ${causeText(cause)}`;
  }
}

/** The Brouillon once the agent's input came back: `taken` after what the box still held. */
export function draftAfterTerminal(kept: string, taken: string): string {
  if (taken === "") return kept;
  if (kept.trim() === "") return taken;
  return `${kept}\n${taken}`;
}

function causeText(cause: unknown): string {
  if (cause instanceof ApiError) return apiErrorMessage(cause.body, cause.message);
  return cause instanceof Error ? cause.message : String(cause);
}
