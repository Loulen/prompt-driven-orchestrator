/**
 * The status of a Run or of a node as the core draws it: its word, its tone, and
 * the glyph in the centre of its gear (`StatusGear`, CORE-318).
 */
import type { NodeStatus } from "../../generated/NodeStatus";
import type { RunStatus } from "../../generated/RunStatus";
import type { StatusTone } from "./tones";
import type { StatusGlyph } from "./statusGlyph";

export interface StatusMeta {
  label: string;
  tone: StatusTone;
  glyph: StatusGlyph;
}

export const statusMeta = (label: string, tone: StatusTone, glyph: StatusGlyph): StatusMeta => ({
  label,
  tone,
  glyph,
});
const meta = statusMeta;

export const RUN_STATUS: Record<RunStatus | "stalled", StatusMeta> = {
  running: meta("Running", "running", "hub"),
  awaiting_user: meta("Awaiting you", "awaiting", "question"),
  completed: meta("Completed", "done", "check"),
  failed: meta("Failed", "failed", "cross"),
  skipped: meta("Skipped", "skipped", "arrow"),
  halted: meta("Halted", "blocked", "stop"),
  paused: meta("Paused", "blocked", "pause"),
  // API 0.46: the same drawing as a node that waits for a place (the session
  // cap), neutral: nobody has to act.
  waiting_for_runner: meta("Waiting for a Runner", "skipped", "hourglass"),
  // CORE-441: its Runner clones it; neutral too, nobody has to act. Nothing of
  // it started yet: an empty gear that stands still.
  preparing: meta("Preparing", "skipped", "none"),
  archived: meta("Archived", "skipped", "archive"),
  stalled: meta("Stalled", "skipped", "hourglass"),
};

export const NODE_STATUS: Record<NodeStatus, StatusMeta> = {
  pending: meta("Pending", "skipped", "none"),
  waiting: meta("Waiting", "skipped", "hourglass"),
  running: meta("Running", "running", "hub"),
  awaiting_user: meta("Awaiting you", "awaiting", "question"),
  completed: meta("Completed", "done", "check"),
  skipped: meta("Skipped", "skipped", "arrow"),
  failed: meta("Failed", "failed", "cross"),
  stopped: meta("Stopped", "skipped", "stop"),
  stale: meta("Stale", "skipped", "clock"),
  // A person has to act: the awaiting colour.
  interrupted: meta("Interrupted", "awaiting", "slash"),
};

/** The tone a node's status is drawn in. */
export function nodeStatusTone(status: NodeStatus): StatusTone {
  return NODE_STATUS[status].tone;
}

/** The tone a Run's status is drawn in. */
export function runStatusTone(status: RunStatus | "stalled"): StatusTone {
  return RUN_STATUS[status].tone;
}
