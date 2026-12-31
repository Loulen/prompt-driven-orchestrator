/**
 * What an archive takes (CORE-771): the daemon archives a Run with its
 * finished descendants, and refuses it while one of them is live. Pure: the
 * module that sends the requests is `store/runsList/archivingRuns.ts`.
 */
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { isLiveRun } from "./runStatus";
import { ancestorIds } from "./runTree";

/** One request to send: a Run, and every Run that leaves with it. */
export interface ArchiveRoot {
  id: string;
  /** Its name, else its id. */
  label: string;
  /** The Run itself, then its finished descendants, those a filter hides included. */
  family: string[];
}

function finishedDescendants(runs: readonly RunListEntry[], rootId: string): string[] {
  const out: string[] = [];
  const seen = new Set([rootId]);
  const walk = (parentId: string) => {
    for (const r of runs) {
      if (r.parent_run_id !== parentId || seen.has(r.run_id)) continue;
      seen.add(r.run_id);
      if (!isLiveRun(r.status) && r.status !== "archived") out.push(r.run_id);
      walk(r.run_id);
    }
  };
  walk(rootId);
  return out;
}

/**
 * The requests that archive the Runs `chosen` of `runs` (the whole list, not
 * the filtered one), in the list's order: one per root. A Run whose ancestor
 * is chosen too sends none, since it leaves with that ancestor; so does one
 * that is archived already, or no longer listed.
 */
export function archiveRoots(runs: RunListEntry[], chosen: Iterable<string>): ArchiveRoot[] {
  const ids = new Set(chosen);
  return runs
    .filter((r) => ids.has(r.run_id) && r.status !== "archived")
    .filter((r) => !ancestorIds(runs, r.run_id).some((id) => ids.has(id)))
    .map((r) => ({
      id: r.run_id,
      label: r.name || r.run_id,
      family: [r.run_id, ...finishedDescendants(runs, r.run_id)],
    }));
}

/** Why a finished Run cannot be archived yet: `live` of its descendants are; `undefined` without any. */
export function liveChildrenReason(live: number): string | undefined {
  if (live === 0) return undefined;
  return `${live} child run${live === 1 ? "" : "s"} still running`;
}
