/**
 * The life-cycle groupings of a Run status, shared by every view of a Run.
 */

import type { RunStatus } from "../../shared/generated/RunStatus";
import type { WaitReason } from "../../shared/generated/WaitReason";

export function isLiveRun(status: RunStatus): boolean {
  return status === "running" || status === "awaiting_user" || status === "paused" || status === "waiting_for_runner" || status === "preparing";
}

/** A Run en attente (API 0.46): created, nothing started until a Runner takes it. */
export function isWaitingForRunner(status: RunStatus | undefined | null): boolean {
  return status === "waiting_for_runner";
}

/** « 1st », « 2nd », « 3rd », « 11th »: a waiting Run's place in the queue. */
export function ordinal(rank: number): string {
  const tens = rank % 100;
  if (tens >= 11 && tens <= 13) return `${rank}th`;
  switch (rank % 10) {
    case 1:
      return `${rank}st`;
    case 2:
      return `${rank}nd`;
    case 3:
      return `${rank}rd`;
    default:
      return `${rank}th`;
  }
}

/**
 * A run with an actively-running (or user-awaiting) node — the states in which
 * the App auto-snaps the selection to that node so its terminal is shown at
 * once. NARROWER than `isLiveRun`: a `paused` run does not auto-snap, so its
 * Run-info panel is already reachable by deselecting. This is exactly the set
 * where the panel is otherwise unreachable, so the canvas exposes an explicit
 * toggle for it (#465 slice 2, F1). Keep the auto-snap guard and that toggle's
 * visibility on this single predicate so they can never drift apart.
 */
export function isNodeActiveRun(status: RunStatus): boolean {
  return status === "running" || status === "awaiting_user";
}

/**
 * Mirror of Rust `RunStatus::is_terminal()` (the total complement of `is_live`):
 * `{completed, failed, skipped, halted, archived}`. NOTE this INCLUDES
 * `archived` — callers that gate on "terminal AND not archived" (e.g. the
 * "Open session" shell action, #316) must exclude `archived` explicitly.
 */
export function isTerminalRun(status: RunStatus): boolean {
  return !isLiveRun(status);
}

/** A waiting Run's place, as its row's second line says it: « waiting for a Runner · 1st ». */
export function waitingLine(rank: number | null | undefined): string {
  return rank ? `waiting for a Runner · ${ordinal(rank)}` : "waiting for a Runner";
}

/** What a waiting Run says under its title: nothing started, and when it starts. */
export const WAITING_FOR_RUNNER_TEXT =
  "Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place.";

/** « Waiting for a Runner · 1st in line »: a waiting Run's place in the queue. */
export function waitingForRunnerTitle(rank: number | null | undefined): string {
  return rank ? `Waiting for a Runner · ${ordinal(rank)} in line` : "Waiting for a Runner";
}

/** Why a waiting Run waits: what its Runner provider says to the reader (contract 1.10), its
 *  remedy after it, else what a wait is. */
export function waitingText(run: { waiting?: WaitReason }): string {
  const why = run.waiting;
  if (!why) return WAITING_FOR_RUNNER_TEXT;
  const reason = /[.?!…]$/.test(why.reason.trim()) ? why.reason.trim() : `${why.reason.trim()}.`;
  return why.remedy ? `${reason} ${why.remedy}` : reason;
}
