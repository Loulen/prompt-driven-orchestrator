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
  stalled: "Stalled",
};
