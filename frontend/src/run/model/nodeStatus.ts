import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunStatus } from "../../shared/generated/RunStatus";
import type { MarkVerdict } from "../store/useNodeRun";
import { nodeIterationTimings } from "./iterationDuration";

/**
 * The statuses Approve is offered on, in the Inspector as in the
 * command field: those the daemon completes (its transition guard takes a
 * `running`, `awaiting_user` or `failed` iteration, and a node `waiting` for a
 * session slot when a person marks it done, CORE-527). An `interrupted` node
 * re-drives on Reopen, a `stale` one (historical Runs) on Retry: the daemon
 * refuses to complete either.
 */
const MARK_COMPLETABLE: ReadonlySet<NodeStatus> = new Set(["awaiting_user", "running", "failed", "waiting"]);

/**
 * Whether Approve is offered on a node of this status, in a Run of
 * this status: the daemon reopens a settled Run to complete it, never a
 * paused one (resumed first) nor an archived one.
 */
export const isMarkCompletable = (status: NodeStatus, run: RunStatus): boolean =>
  MARK_COMPLETABLE.has(status) && run !== "paused" && run !== "archived";

/**
 * The statuses a Retry re-drives (#598, ADR-0049, ADR-0086), a live one
 * included: one list for the node panel and the command field, so Ctrl+K
 * offers Retry wherever the panel does (CORE-206).
 */
export const RETRYABLE: ReadonlySet<NodeStatus> = new Set([
  "running",
  "completed",
  "failed",
  "stopped",
  "stale",
  "interrupted",
  "skipped",
]);

/**
 * Whether the daemon only turned the completion down (its transition guard):
 * the node is left as it was, not failed, though the refusal is final.
 */
export const completionRejected = (v: MarkVerdict): boolean =>
  v.kind === "refused" && v.slug === "completion_rejected";

/**
 * Three tones, because the three answers demand three different reactions:
 * `await` = it is still your turn, `failed` = the node is failed *now*,
 * `stopped` = refused with no state change, or indeterminable.
 */
export function verdictTone(v: MarkVerdict): "await" | "failed" | "stopped" | "done" {
  switch (v.kind) {
    case "completed":
      return "done";
    case "noop":
      return "stopped";
    case "pending":
      return "stopped";
    case "error":
      return "failed";
    case "refused":
      if (v.recoverable === true) return "await";
      if (v.recoverable === false && !completionRejected(v)) return "failed";
      return "stopped";
  }
}

/**
 * What a delivery's cause says when its push failed on a provided Runner, before
 * git's own cause. Verbatim from the daemon (`PUSH_FAILED`,
 * `crates/pdo-runner/src/domain/push_failure.rs`): change both together.
 */
export const PUSH_FAILED_CAUSE = "push of the Run's branch to its remote failed";

/**
 * Why a call (Approve, Auto-approve) produced no verdict: the daemon answered that
 * the node's delivery failed (`delivery_failed`), its push or another step, or it
 * was not reached at all (`undefined`).
 */
export type CallFailure = "push" | "delivery";

/** The delivery failure a cause reads as: its push when it says so. */
export function deliveryFailureOf(cause: string): CallFailure {
  return cause.includes(PUSH_FAILED_CAUSE) ? "push" : "delivery";
}

/**
 * The title of a call that produced no verdict (CORE-405): a push the remote
 * refused is no unreachable daemon, and says so.
 */
export function callFailureTitle(failure: CallFailure | undefined): string {
  switch (failure) {
    case "push":
      return "Push to origin failed";
    case "delivery":
      return "Delivery failed";
    default:
      return "Could not reach the daemon";
  }
}

// The prefix of a lost Runner's interruption reason (`runner_lost: <detail>`,
// CORE-388).
export const RUNNER_LOST_PREFIX = "runner_lost: ";

/**
 * Whether an interrupted node's Runner was lost: its gesture is then a
 * Relaunch on another Runner, from its Point de reprise (ADR-0133), named so
 * on the banner and the node bar alike (FP of CORE-492).
 */
export function lostItsRunner(reason: string | null | undefined): boolean {
  return reason?.startsWith(RUNNER_LOST_PREFIX) ?? false;
}

/**
 * Whether the interrupted banner's button is a Retry rather than a Recover: a
 * script holds no conversation, and « Relaunch » moves the Run of a lost Runner.
 */
export function reopensByRetry(node: Pick<NodeState, "failure_reason">, isScript: boolean): boolean {
  return isScript || lostItsRunner(node.failure_reason);
}

/**
 * The verb of a node's retry on every surface (banner, node bar, its
 * confirmation, Ctrl+K): Relaunch for an interrupted node whose Runner was
 * lost, `otherwise` for any other (FP of CORE-492: Reopen, Retry and
 * « relaunch the node » named the one gesture).
 */
export function retryVerb<V extends string>(
  status: NodeStatus,
  reason: string | null | undefined,
  otherwise: V,
): V | "Relaunch" {
  return status === "interrupted" && lostItsRunner(reason) ? "Relaunch" : otherwise;
}

/**
 * Whether a dead session's cause establishes its work intact (CORE-405): its
 * harness exited by itself with code 0, as its Runner told. A session found gone,
 * killed or exited in error establishes nothing.
 */
export function exitedCleanly(reason: string | null | undefined): boolean {
  return reason != null && /ended with exit code 0(?!\d)/.test(reason);
}

/**
 * How a session told dead by its Runner ended, when that end puts its work in
 * doubt (CORE-405): a non-zero exit code, a signal, an unknown or unread exit
 * status — the wording of `session_end_reason`
 * (`crates/pdo-runner/src/domain/session_end.rs`). `null` when the cause says
 * nothing of the kind (a clean exit, a session found gone).
 */
export function abnormalSessionEnd(reason: string | null | undefined): string | null {
  if (!reason) return null;
  const code = /ended with exit code (-?\d+)/.exec(reason);
  if (code) return code[1] === "0" ? null : `exit code ${code[1]}`;
  const signal = /was killed by signal (\d+)/.exec(reason);
  if (signal) return `killed by signal ${signal[1]}`;
  if (reason.includes("ended, its exit status unknown")) return "exit status unknown";
  if (reason.includes("closed before its exit status could be read")) return "exit status not read";
  return null;
}

export function verdictHeadline(v: MarkVerdict): string {
  switch (v.kind) {
    case "pending":
      return "Approving…";
    case "completed":
      return "Approved.";
    case "noop":
      return `Already complete — nothing to do (${v.reason})`;
    case "error":
      return `${callFailureTitle(v.failure)} — ${v.message}`;
    case "refused":
      if (v.recoverable === true) return `Refused, still your turn — ${v.message}`;
      if (v.recoverable === false && !completionRejected(v)) return `Refused, the node is now failed — ${v.message}`;
      return `Refused — ${v.message}`;
  }
}

/**
 * Does this node's failure come from output validation? (#490)
 *
 * `includes`, **not** an equality or a `startsWith`: the two reasons are
 * `"output validation failed"` (after retry) and `"script output validation failed"`
 * (the `script` fail-fast), and the second neither equals nor starts with the first.
 * Both banner gates use this one predicate, inverted — two separate tests would let
 * both fire, or neither.
 */
export function isOutputValidationFailure(node: NodeState): boolean {
  return node.failure_reason?.includes("output validation failed") ?? false;
}

// The session is settled — the tmux session is gone, so the terminal WebSocket
// would attach to a dead session. `{completed, skipped, failed, stopped,
// interrupted}` is exactly the "settled" tier of `pollInterval` (5s). A `skipped`
// node never held a session at all (#620); `interrupted` belongs here too (#598 /
// ADR-0049): its tmux session is *definitively* dead (that death is what produced
// the status), so attaching would only spam "can't find session" — open minimized
// and prioritise the Outputs, exactly like the other settled states. A Retry
// revives the session and flips back to split (`onRetryStarted`). `stale` is
// EXCLUDED unless archived: its tmux session is typically still alive and recovery
// happens *inside* the terminal (nudge / Stop / Retry). An archived run overrides
// everything (its worktree + session are torn down). An unknown future status
// falls on the non-terminated (live) side.
export function nodeSessionEnded(status: NodeStatus, isArchived?: boolean): boolean {
  if (isArchived) return true;
  return (
    status === "completed" ||
    status === "skipped" ||
    status === "failed" ||
    status === "stopped" ||
    status === "interrupted"
  );
}

/**
 * The status of iteration `iter` of the node as the panel shows it: its row's,
 * the current one of a `waiting` node reading `waiting` (CORE-527), the node's
 * own when the row is missing.
 */
export function iterationStatusOnShow(node: NodeState, iter: number): NodeStatus {
  return nodeIterationTimings(node).find((i) => i.iter === iter)?.status ?? node.status;
}

/**
 * When iteration `iter` of the node started, as the panel shows it: its row's,
 * the node's own for the current iteration whose row lacks it; `null` when
 * unknown. The terminal reads a change of it as a restart in place (CORE-653).
 */
export function iterationStartOnShow(node: NodeState, iter: number): string | null {
  return nodeIterationTimings(node).find((i) => i.iter === iter)?.started_at ?? null;
}

/**
 * Whether the node's panel attaches a terminal to iteration `selectedIter`:
 * not before the node starts, nor on the current iteration of a node `waiting`
 * for a session slot, which holds no session (CORE-527: a throttled Restart
 * killed it, or it never had one), nor on an item that waits while others work
 * (CORE-675). An older iteration still reads its pane.
 */
export function terminalShown(
  node: Pick<NodeState, "status" | "iter"> & Partial<Pick<NodeState, "iterations">>,
  selectedIter: number,
): boolean {
  if (node.status === "pending") return false;
  if (node.status === "waiting" && selectedIter === node.iter) return false;
  return !node.iterations?.some((it) => it.iter === selectedIter && it.status === "waiting");
}

/** Why no terminal shows on iteration `selectedIter`, whose status is `status`. */
export function terminalPlaceholder(node: NodeState, status: NodeStatus = node.status): string {
  switch (status) {
    case "pending":
      return "Not started yet";
    case "waiting":
      // Admission-throttled: ready, but the session cap is reached.
      return "Waiting for a free session slot";
    case "completed":
      return "Session ended.";
    case "skipped":
      // #620: never ran — its producing branch was not taken.
      return `Skipped: ${node.skip_reason ?? "branch not taken"}`;
    case "failed":
      return `Failed: ${node.failure_reason ?? "unknown reason"}`;
    case "stopped":
      return `Stopped: ${node.failure_reason ?? "user stopped"}`;
    case "stale":
      return "Agent idle — outputs incomplete";
    case "interrupted":
      // #598 / ADR-0049: the session died on an infra incident, the work is
      // presumed intact — Reopen/Retry re-drives it.
      return `Interrupted: ${node.failure_reason ?? "session died — reopen or retry"}`;
    case "running":
      return "Connecting...";
    case "awaiting_user":
      return "Waiting for user interaction...";
  }
}
