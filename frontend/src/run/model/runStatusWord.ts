import type { RunListEntry } from "../../shared/generated/RunListEntry";

/** A Run's status in words, as its row names it (a stalled Run included). */
export const RUN_STATUS_WORD: Record<RunListEntry["status"] | "stalled", string> = {
  running: "Running",
  awaiting_user: "Awaiting you",
  completed: "Completed",
  failed: "Failed",
  skipped: "Skipped",
  halted: "Halted",
  paused: "Paused",
  archived: "Archived",
  waiting_for_runner: "Waiting for a Runner",
  preparing: "Preparing",
  stalled: "Stalled",
};

/** The status a Run's row draws, and its word. */
export interface RowStatus {
  status: RunListEntry["status"] | "stalled";
  word: string;
}

/**
 * The status a Run's row draws: a stalled Run shows its own steady mark over
 * its still-`running` status (#180), an archived one the status it ended on,
 * said archived (CORE-377), or « archived » when it was archived live. A
 * status this front does not know yet (a newer daemon) reads as running.
 */
export function rowStatus(run: RunListEntry): RowStatus {
  if (run.stalled) return { status: "stalled", word: RUN_STATUS_WORD.stalled };
  const from = run.status === "archived" ? run.archived_from : undefined;
  if (from && from in RUN_STATUS_WORD) return { status: from, word: `${RUN_STATUS_WORD[from]}, archived` };
  const status = run.status in RUN_STATUS_WORD ? run.status : "running";
  return { status, word: RUN_STATUS_WORD[status] };
}
