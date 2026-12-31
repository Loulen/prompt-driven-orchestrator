import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { fuzzy, isRelevant } from "../../app/palette/fuzzy";
import { openedFrom } from "./listedSessions";

/**
 * CORE-377 — the Recherche de Runs (CONTEXT.md): a free text matched fuzzily
 * against a Run's name, its Pipeline's name (what opened it, for a Run de
 * session) and its id, with the command
 * field's algorithm (`app/palette/fuzzy.ts`). The daemon runs the same one on
 * the archived Runs (`crates/pdo-run/src/domain/run_search.rs`): one query
 * finds the same Runs in both sections. Never kept by the browser.
 */

/** Where a query found a Run: the matched letters of its name and of its
 *  Pipeline (of what opened it, for a Run de session). */
export interface RunSearchHits {
  name: number[];
  pipeline: number[];
}

/** The text a Run's row shows as its name. */
export function runTitle(run: RunListEntry): string {
  return run.name || run.run_id;
}

/** Whether `query` is something to search: a blank one finds every Run. */
export function isSearching(query: string): boolean {
  return query.trim().length > 0;
}

/** Where `query` finds `run`; `null` when it does not. */
export function searchRun(run: RunListEntry, query: string): RunSearchHits | null {
  if (!isSearching(query)) return { name: [], pipeline: [] };
  const hits = (text: string) => {
    const match = fuzzy(query, text);
    return isRelevant(match, query) ? match.hits : null;
  };
  const name = run.name ? hits(run.name) : null;
  const pipeline = hits(run.session ? openedFrom(run.session) : run.pipeline_name);
  if (name === null && pipeline === null && hits(run.run_id) === null) return null;
  return { name: name ?? [], pipeline: pipeline ?? [] };
}

/** Whether `query` finds `run`. */
export function runMatchesSearch(run: RunListEntry, query: string): boolean {
  return searchRun(run, query) !== null;
}
