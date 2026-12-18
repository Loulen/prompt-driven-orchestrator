/**
 * A terminal's identity (CONTEXT.md « Identité du terminal »): what you are
 * looking at, named by the Run first, then what runs inside it (a node,
 * « Manager », « Shell »). The tmux session name (`pdo-<run_id>-<node_id>-iter-N`)
 * is a technical id, never the title: the session chip carries it.
 */
export const IDENTITY_SEPARATOR = " › ";

export type SessionCopyFeedback = "copied" | "failed" | null;

/**
 * The Run's name as the identity shows it, or `null` when the Run has none: a
 * blank name, or the run id standing in for it (as unreadable as a session
 * name).
 */
export function runLabel(name: string | null | undefined, runId?: string | null): string | null {
  const label = name?.trim();
  if (!label || label === runId) return null;
  return label;
}

/** « <Run> › <subject> », or the subject alone when the Run has no name. */
export function terminalTitle(runName: string | null | undefined, subject: string): string {
  const run = runName?.trim();
  return run ? `${run}${IDENTITY_SEPARATOR}${subject}` : subject;
}

/** Tooltip of the session chip: the tmux name, and what a click does. */
export function sessionChipLabel(session: string, feedback: SessionCopyFeedback): string {
  if (feedback === "copied") return "Session name copied";
  if (feedback === "failed") return `Copy failed, tmux session: ${session}`;
  return `tmux session: ${session} (click to copy, for tmux attach -t)`;
}

/** What the bar says beside the chip after a click (the tooltip closes on it);
 *  `null` before any copy. */
export function sessionCopyNotice(feedback: SessionCopyFeedback): string | null {
  if (feedback === "copied") return "Session name copied";
  if (feedback === "failed") return "Copy failed";
  return null;
}
