import { ApiError } from "../../shared/http/client";
import { refusalSentence } from "../../shared/authorization/refusal";

/** What a person reads when the terminal of a session is concealed from them. */
export const TERMINAL_UNAVAILABLE = "This terminal is not available to you.";

/**
 * The sentence of a refused PTY access: the Phrase de refus of a `403`,
 * {@link TERMINAL_UNAVAILABLE} for a concealed one (`404`); `null` for
 * anything else (the daemon unreachable, a breakdown), which refuses nothing.
 */
export function refusalOfAccess(error: unknown): string | null {
  const sentence = refusalSentence(error);
  if (sentence !== null) return sentence;
  return error instanceof ApiError && error.status === 404 ? TERMINAL_UNAVAILABLE : null;
}
