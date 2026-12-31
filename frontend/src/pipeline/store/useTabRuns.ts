import { useState } from "react";
import { useArchivedRunRows } from "../../run/store/runsList/archivedRunRows";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { OpenPipeline } from "./editState";

type RunsById = ReadonlyMap<string, RunListEntry>;

const sameRows = (a: RunsById, b: RunsById) =>
  a.size === b.size && [...a].every(([id, run]) => b.get(id) === run);

/**
 * The Run of each open Run tab, by id. The list leaves the archived Runs out
 * (CORE-377), so a tab whose Run it does not have reads its archived row and,
 * until that row arrives, keeps the last one the list had: the tab never falls
 * back to its pipeline's name when its Run is archived.
 */
export function useTabRuns(tabs: OpenPipeline[], runs: RunListEntry[]): RunsById {
  const ids = tabs.flatMap((tab) => (tab.runId != null ? [tab.runId] : []));
  const listed = new Map(runs.map((run) => [run.run_id, run]));
  const [lastListed, setLastListed] = useState<RunsById>(new Map());
  const nextListed = pick(ids, (id) => listed.get(id) ?? lastListed.get(id));
  if (!sameRows(lastListed, nextListed)) setLastListed(nextListed);

  const archived = useArchivedRunRows(ids.filter((id) => !listed.has(id)));
  return pick(ids, (id) => listed.get(id) ?? archived.get(id) ?? nextListed.get(id));
}

function pick(ids: string[], find: (id: string) => RunListEntry | undefined): RunsById {
  const found = new Map<string, RunListEntry>();
  for (const id of ids) {
    const run = find(id);
    if (run) found.set(id, run);
  }
  return found;
}
