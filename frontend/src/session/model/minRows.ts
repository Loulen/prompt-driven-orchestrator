// The fewest rows an agent's terminal is given, however short its area.
//
// The pilot's grid is the agent's window (ADR-0075), and the daemon reads that
// window to type into it: with the agent's input box out of sight, it takes the
// screen for a dialog of the harness and refuses the Réponse. Measured on
// Claude Code 2.1.358: under 8 rows the box loses its bottom, at 5 only its top
// rule is left.

import type { Dimensions } from "./altBufferResize";

/** The input box and what the harness writes around it, plus a few lines to write in it. */
export const AGENT_MIN_ROWS = 12;

/**
 * `fitted` (what the area shows) with at least `minRows` rows. An area not laid
 * out yet, or hidden, measures nothing usable and is given back as it is.
 */
export function withMinRows(fitted: Dimensions | undefined, minRows: number): Dimensions | undefined {
  if (!fitted || !(fitted.cols > 0) || !(fitted.rows > 0) || fitted.rows >= minRows) return fitted;
  return { cols: fitted.cols, rows: minRows };
}
