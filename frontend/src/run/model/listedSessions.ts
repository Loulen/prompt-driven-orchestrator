import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { SessionOpener } from "../../shared/generated/SessionOpener";
import { isTerminalRun } from "./runStatus";

/**
 * The Runs de session among the Runs: a session an extension opens runs as a
 * Run, which every list leaves out unless it is asked for (« Sessions » of the
 * Filtre de la liste).
 */

/** What the « Sessions » filter shows, as `GET /runs?sessions=` reads it. */
export type SessionsShown = "hidden" | "shown" | "only";

export const SESSIONS_HIDDEN: SessionsShown = "hidden";

export const SESSIONS_CHOICES: { value: SessionsShown; label: string; title: string }[] = [
  { value: "hidden", label: "Hidden", title: "Pipeline runs alone" },
  { value: "shown", label: "Shown", title: "Sessions among the pipeline runs" },
  { value: "only", label: "Only", title: "Sessions alone" },
];

/** What was kept of the filter: anything unknown hides the sessions. */
export function sessionsShownOf(v: unknown): SessionsShown {
  return SESSIONS_CHOICES.find((c) => c.value === v)?.value ?? SESSIONS_HIDDEN;
}

/** Whether the « Sessions » filter keeps `run`. */
export function keepsSession(shown: SessionsShown, run: Pick<RunListEntry, "session">): boolean {
  if (shown === "shown") return true;
  return (shown === "only") === (run.session != null);
}

/** Why a session that still lives is not archived. */
export const TERMINATE_FIRST = "The session is not ended: terminate it first";

/** Whether `run` is a session that has not ended. */
export function liveSession(run: Pick<RunListEntry, "session" | "status">): boolean {
  return run.session != null && !isTerminalRun(run.status);
}

/** What opened a session, as its extension declares it: « <kind> · <name> ». */
export function openedFrom({ kind, name }: Pick<SessionOpener, "kind" | "name">): string {
  return name ? `${kind} · ${name}` : kind;
}

/**
 * The Runs and the Runs de session, read apart, in one list: each session
 * before the first Run started before it. Both keep the daemon's order.
 */
export function withSessions(runs: RunListEntry[], sessions: RunListEntry[]): RunListEntry[] {
  if (sessions.length === 0) return runs;
  const merged: RunListEntry[] = [];
  let next = 0;
  for (const run of runs) {
    while (next < sessions.length && startedAfter(sessions[next], run)) merged.push(sessions[next++]);
    merged.push(run);
  }
  return [...merged, ...sessions.slice(next)];
}

function startedAfter(session: RunListEntry, run: RunListEntry): boolean {
  return run.started_at != null && Date.parse(session.started_at ?? "") > Date.parse(run.started_at);
}
