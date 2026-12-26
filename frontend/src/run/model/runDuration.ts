import { useState, useEffect } from "react";
import { isLiveRun } from "./runStatus";
import type { RunStatus } from "../../shared/generated/RunStatus";
import type { RunState } from "../../shared/generated/RunState";

/**
 * Format an elapsed-milliseconds duration as a compact ladder (`1h 23m` /
 * `4m 12s` / `45s`), rounded to the second as Stats › Performance rounds it: a
 * finished node or Run reads the same everywhere. Returns `null` for a missing/negative/non-finite input so
 * the caller can render "—". Zero-dep (no date library in the repo). (#100)
 */
export function formatDuration(ms: number | null): string | null {
  if (ms == null || !Number.isFinite(ms) || ms < 0) return null;
  const totalSecs = Math.round(ms / 1000);
  const secs = totalSecs % 60;
  const mins = Math.floor(totalSecs / 60) % 60;
  const hrs = Math.floor(totalSecs / 3600);
  if (hrs > 0) return `${hrs}h ${mins}m`;
  if (mins > 0) return `${mins}m ${secs}s`;
  return `${secs}s`;
}

/**
 * Wall-clock duration of a run in milliseconds, derived client-side (#100).
 * Ticks once a second while the run is live and not yet completed; freezes at
 * `completed_at` once terminal. Returns `null` when `startedAt` is missing or
 * unparseable, and while the Run waits for a Runner or is prepared on one (nothing has started). Wall-clock includes paused spans (J3). Modeled on
 * the list clock of `shared/ui/leftList/clock`.
 */
export function useRunDuration(
  startedAt: string | null | undefined,
  completedAt: string | null | undefined,
  status: RunStatus | undefined,
): number | null {
  const [now, setNow] = useState(() => Date.now());
  // API 0.46: a Run waiting for a Runner has not started: no duration yet;
  // nor one its Runner prepares (CORE-442).
  const waits = status === "waiting_for_runner" || status === "preparing";
  const ticking = !!startedAt && !waits && completedAt == null && status != null && isLiveRun(status);

  useEffect(() => {
    if (!ticking) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [ticking]);

  if (!startedAt || waits) return null;
  const start = Date.parse(startedAt);
  if (Number.isNaN(start)) return null;
  const end = completedAt ? Date.parse(completedAt) : now;
  if (Number.isNaN(end)) return null;
  return Math.max(0, end - start);
}

/** What a Run's start reads from: its creation, its leaving the queue of the Runners, and why it never started. */
export type RunStartFields = Pick<RunState, "status" | "started_at" | "left_queue_at" | "never_had_a_runner">;

/** When a Run's start shows, and how (API 0.46). */
export interface RunStart {
  /** « Created » for a Run nothing of which started yet (waiting, preparing, or stopped meanwhile); « Started » otherwise. */
  label: "Created" | "Started";
  /** The instant of that label: its creation, or its start. */
  at: string | null;
  /** When its execution began, the instant its duration runs from: `null` while nothing of it started. */
  ranFrom: string | null;
  /** How long a Run that waited for a Runner waited, from its creation to its start; `null` for any other. */
  waitedMs: number | null;
}

/**
 * The start of a Run. A Run that waited for a Runner starts when it leaves
 * the queue (`left_queue_at`), its `started_at` staying its creation: its
 * waiting is not execution time. A Run still waiting, or stopped while it
 * waited (`never_had_a_runner`), was created and never started.
 */
export function runStart(run: RunStartFields): RunStart {
  const created = run.started_at ?? null;
  if (run.status === "waiting_for_runner" || run.status === "preparing" || run.never_had_a_runner) {
    return { label: "Created", at: created, ranFrom: null, waitedMs: null };
  }
  const left = run.left_queue_at ?? null;
  if (!left) return { label: "Started", at: created, ranFrom: created, waitedMs: null };
  const waited = created ? Date.parse(left) - Date.parse(created) : NaN;
  return { label: "Started", at: left, ranFrom: left, waitedMs: Number.isFinite(waited) && waited >= 0 ? waited : null };
}
