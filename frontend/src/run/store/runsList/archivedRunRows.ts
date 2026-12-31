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
import { keepSame } from "../../../shared/lib/keepSame";
import { fetchArchivedRuns } from "../../api/runs";
import { onArchivedRunsChanged } from "./useArchivedRuns";

type Rows = ReadonlyMap<string, RunListEntry>;

const useRowsStore = create<{ rows: Rows }>(() => ({ rows: new Map() }));

/** How many readers show each Run. */
const readers = new Map<string, number>();
/** The reads under way; `again` when the archived Runs changed meanwhile. */
const reading = new Map<string, { again: boolean }>();

/** Hold `row`; the same row as before changes nothing, so draws nothing. */
function hold(row: RunListEntry): void {
  const { rows } = useRowsStore.getState();
  const held = rows.get(row.run_id);
  const kept = held ? keepSame(held, row) : row;
  if (kept !== held) useRowsStore.setState({ rows: new Map(rows).set(row.run_id, kept) });
}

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
  if (row) hold(row);
  if (current.again && readers.has(runId)) void read(runId);
}

/** Read `runId`, or read it again once the read under way, now too old, ends. */
function readFresh(runId: string): void {
  const current = reading.get(runId);
  if (current) current.again = true;
  else void read(runId);
}

function readShownAgain(): void {
  for (const runId of readers.keys()) readFresh(runId);
}

let stopListening: (() => void) | null = null;

/**
 * Show `runIds` until released: each is read at its first reader (a row held
 * from before may be out of date, nobody listened meanwhile), then again at
 * each change.
 */
function show(runIds: string[]): () => void {
  stopListening ??= onArchivedRunsChanged(readShownAgain);
  for (const runId of runIds) {
    const shown = readers.get(runId) ?? 0;
    readers.set(runId, shown + 1);
    if (!shown) readFresh(runId);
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
  useEffect(() => {
    if (!asked) return;
    const release = show(asked.split("\n"));
    // Released once the next ids are shown: a Run in both is not read again.
    return () => queueMicrotask(release);
  }, [asked]);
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
