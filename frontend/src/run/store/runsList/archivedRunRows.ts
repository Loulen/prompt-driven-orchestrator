/**
 * The archived Runs the page shows outside the section Archived (an open tab,
 * its canvas), one row each. The list leaves them out (CORE-377) and the Run's
 * own state does not say what it ended on: their row, read by id and shared by
 * every reader, has both the name and `archived_from`.
 */
import { useEffect, useState } from "react";
import { create } from "zustand";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { RunState } from "../../../shared/generated/RunState";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { fetchArchivedRuns } from "../../api/runs";
import { onArchivedRunsChanged } from "./useArchivedRuns";

type Rows = ReadonlyMap<string, RunListEntry>;

const useRowsStore = create<{ rows: Rows }>(() => ({ rows: new Map() }));

/** How many readers show each Run. */
const readers = new Map<string, number>();
/** The reads under way; `again` when the archived Runs changed meanwhile. */
const reading = new Map<string, { again: boolean }>();

/** Read the row of `runId`. No answer, or none of that id, leaves what is held. */
async function read(runId: string): Promise<void> {
  const current = { again: false };
  reading.set(runId, current);
  // `q` is a fuzzy search on the name and the pipeline too: other Runs may
  // come with this one, or before it.
  const query = new URLSearchParams({ archived: "only", q: runId }).toString();
  const row = await fetchArchivedRuns(query).then(
    ({ runs }) => runs.find((r) => r.run_id === runId),
    () => undefined,
  );
  // Forgotten meanwhile (tests).
  if (reading.get(runId) !== current) return;
  reading.delete(runId);
  if (row) useRowsStore.setState((s) => ({ rows: new Map(s.rows).set(runId, row) }));
  if (current.again && readers.has(runId)) void read(runId);
}

function readShownAgain(): void {
  for (const runId of readers.keys()) {
    const current = reading.get(runId);
    if (current) current.again = true;
    else void read(runId);
  }
}

let stopListening: (() => void) | null = null;

/** Show `runIds`: read those not held yet, and all again on each change, until released. */
function show(runIds: string[]): () => void {
  stopListening ??= onArchivedRunsChanged(readShownAgain);
  for (const runId of runIds) {
    readers.set(runId, (readers.get(runId) ?? 0) + 1);
    if (!useRowsStore.getState().rows.has(runId) && !reading.has(runId)) void read(runId);
  }
  return () => {
    for (const runId of runIds) {
      const left = (readers.get(runId) ?? 1) - 1;
      if (left > 0) readers.set(runId, left);
      else readers.delete(runId);
    }
    if (readers.size > 0) return;
    stopListening?.();
    stopListening = null;
  };
}

/** The rows held of the archived Runs, by id, those of `runIds` asked for. */
export function useArchivedRunRows(runIds: string[]): Rows {
  const asked = [...new Set(runIds)].sort().join("\n");
  useEffect(() => (asked ? show(asked.split("\n")) : undefined), [asked]);
  return useRowsStore((s) => s.rows);
}

/**
 * The status `run` ended on: its own while it is not archived, else the one it
 * was archived from, `undefined` when it was archived live or while unknown.
 * Until an archived Run's row arrives, the last status seen here stands in, so
 * that archiving a Run on screen does not blink.
 */
export function useEndedOn(run: Pick<RunState, "run_id" | "status"> | null): RunStatus | undefined {
  const [seen, setSeen] = useState<{ runId: string; status: RunStatus } | null>(null);
  const archived = run?.status === "archived";
  if (run && !archived && (seen?.runId !== run.run_id || seen.status !== run.status)) {
    setSeen({ runId: run.run_id, status: run.status });
  }
  const rows = useArchivedRunRows(run && archived ? [run.run_id] : []);
  if (!run) return undefined;
  if (!archived) return run.status;
  const row = rows.get(run.run_id);
  if (row) return row.archived_from;
  return seen?.runId === run.run_id ? seen.status : undefined;
}

/** Forget every row and every read under way (tests). */
export function resetArchivedRunRows(): void {
  reading.clear();
  useRowsStore.setState({ rows: new Map() });
}
