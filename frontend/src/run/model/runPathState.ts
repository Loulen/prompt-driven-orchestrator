/** The sentence that ends the Path of a Run with no node at work: how the Run ended, or what it waits for. */
import type { RunState } from "../../shared/generated/RunState";
import type { RunStatus } from "../../shared/generated/RunStatus";
import { isLiveRun } from "./runStatus";

/** What the daemon writes as the reason of a Run a person cancelled (`CANCELLED`, `commands/cancel.rs`). */
const CANCELLED = "cancelled";

const SENTENCE: Record<RunStatus, string> = {
  completed: "The Run reached End",
  failed: "The Run failed",
  halted: "The Run was halted",
  skipped: "The Run was skipped",
  awaiting_user: "The Run waits for you",
  paused: "The Run is paused",
  running: "The Run is at work",
  waiting_for_runner: "The Run waits for a Runner",
  preparing: "The Run is being prepared",
  archived: "The Run was archived",
};

/** `endedOn`: the status an archived Run ended on, when known (`useEndedOn`). */
export function runPathState(run: RunState, endedOn: RunStatus | undefined): { status: RunStatus; text: string } {
  // Archived while it was live, it ended on nothing.
  const ended = endedOn && !isLiveRun(endedOn) ? endedOn : run.status;
  const status = run.status === "archived" ? ended : run.status;
  if (status === "halted" && run.failure_reason === CANCELLED) return { status, text: "The Run was cancelled" };
  if (status === "running" && Object.values(run.nodes).some((n) => n.status === "waiting")) {
    return { status, text: "The Run waits for a free session slot" };
  }
  return { status, text: SENTENCE[status] };
}
