import { useCallback, useEffect, useRef, useState } from "react";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { fetchArchivedRuns } from "../../api/runs";
import { ARCHIVED_PAGE_SIZE, archivedQueryString, type ArchivedQuery } from "../../model/runListQuery";
import { SEARCH_DEBOUNCE_MS } from "../../model/runSearch";

/**
 * CORE-377 — the section Archived (CONTEXT.md « Archivés à la demande »): the
 * archived Runs are not in the list; the section asks the daemon for them at
 * its opening, by pages of {@link ARCHIVED_PAGE_SIZE}, the most recently
 * archived first, the next page when the reader reaches the bottom. Folded,
 * it only asks how many there are. The filter and the search go in the
 * query: a change starts again from the first page. An archival pushed by the
 * event stream ({@link announceArchivedRunsChanged}) reads the pages again.
 */

const ARCHIVED_CHANGED = "pdo:archived-runs-changed";

/** The archived Runs changed (a Run archived, one forgotten, a resync). */
export function announceArchivedRunsChanged(): void {
  window.dispatchEvent(new Event(ARCHIVED_CHANGED));
}

/** Call `listener` at each change of the archived Runs; hands back the way to stop. */
export function onArchivedRunsChanged(listener: () => void): () => void {
  window.addEventListener(ARCHIVED_CHANGED, listener);
  return () => window.removeEventListener(ARCHIVED_CHANGED, listener);
}

/**
 * The archived parents the listed Runs name (`parent_name`, `parent_status`):
 * not listed, but their children's rows link to them.
 */
export function archivedParentsOf(runs: RunListEntry[]): RunListEntry[] {
  const listed = new Set(runs.map((r) => r.run_id));
  const parents = new Map<string, RunListEntry>();
  for (const r of runs) {
    const id = r.parent_run_id;
    if (!id || listed.has(id) || r.parent_status !== "archived" || parents.has(id)) continue;
    parents.set(id, {
      run_id: id,
      name: r.parent_name,
      pipeline_name: "",
      status: "archived",
      stalled: false,
      started_at: null,
      effective_repo: r.effective_repo,
    });
  }
  return [...parents.values()];
}

interface Loaded {
  /** The query these Runs answer, and whether the section was open. */
  asked: string;
  open: boolean;
  runs: RunListEntry[];
  /** How many archived Runs the query keeps; `null` before the first answer. */
  total: number | null;
  /** How many of them are an incomplete archive (CORE-586). */
  incomplete: number;
  /** The last read failed (the daemon unreachable). */
  failed: boolean;
}

/** The search, once the reader stopped typing. */
function useSettled(value: string): string {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setSettled(value), value.trim() ? SEARCH_DEBOUNCE_MS : 0);
    return () => clearTimeout(t);
  }, [value]);
  return settled;
}

export function useArchivedRuns(query: ArchivedQuery, open: boolean) {
  const search = useSettled(query.search);
  // The query without its page: what starts the section again from the top.
  const asked = archivedQueryString({ ...query, search }, { offset: 0, limit: 0 });
  const [changes, setChanges] = useState(0);
  const request = `${asked}#${open ? "open" : "folded"}#${changes}`;
  const [loaded, setLoaded] = useState<Loaded>({
    asked: "",
    open: false,
    runs: [],
    total: null,
    incomplete: 0,
    failed: false,
  });
  const [loadingMore, setLoadingMore] = useState(false);
  // What the effect reads of the last answer: how many Runs a refresh reloads.
  const shown = useRef({ asked: "", count: 0 });
  const more = useRef<AbortController | null>(null);

  useEffect(() => onArchivedRunsChanged(() => setChanges((n) => n + 1)), []);

  useEffect(() => {
    const abort = new AbortController();
    more.current?.abort();
    // Folded: the count alone. Open: the first page, or as many as the
    // reader had loaded when the same query is read again.
    const again = shown.current.asked === asked ? shown.current.count : 0;
    const limit = open ? Math.max(ARCHIVED_PAGE_SIZE, again) : 0;
    const base = archivedQueryString({ ...query, search }, { offset: 0, limit });
    fetchArchivedRuns(base, abort.signal).then(
      ({ runs, total, incomplete }) => {
        shown.current = { asked, count: runs.length };
        setLoaded({ asked, open, runs, total, incomplete: incomplete ?? 0, failed: false });
      },
      () => {
        // Aborted by a newer request: nothing to say. Unreachable: the
        // section stops loading and says so; the next event or opening asks again.
        if (!abort.signal.aborted) setLoaded((prev) => ({ ...prev, asked, open, failed: true }));
      },
    );
    return () => abort.abort();
    // `asked` stands for `query` and `search`; `request` for `open` and the changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request]);

  // The pages of this query, open: a refresh keeps showing them meanwhile.
  const current = open && loaded.open && loaded.asked === asked;
  // A refresh reloads as many Runs as the reader has.
  useEffect(() => {
    if (current) shown.current = { asked, count: loaded.runs.length };
  }, [current, asked, loaded.runs.length]);
  const runs = current ? loaded.runs : [];
  const total = loaded.total;
  const hasMore = current && !loaded.failed && total !== null && runs.length < total;

  const loadMore = useCallback(() => {
    if (!hasMore || loadingMore) return;
    const abort = new AbortController();
    more.current = abort;
    setLoadingMore(true);
    const page = archivedQueryString({ ...query, search }, { offset: runs.length, limit: ARCHIVED_PAGE_SIZE });
    fetchArchivedRuns(page, abort.signal)
      .then(({ runs: next, total: all, incomplete }) => {
        setLoaded((prev) => {
          if (prev.asked !== asked || !prev.open) return prev;
          const known = new Set(prev.runs.map((r) => r.run_id));
          const merged = [...prev.runs, ...next.filter((r) => !known.has(r.run_id))];
          return { ...prev, runs: merged, total: all, incomplete: incomplete ?? prev.incomplete };
        });
      })
      .catch(() => {
        // Aborted, or unreachable: the bottom asks again at the next scroll.
      })
      .finally(() => {
        if (more.current === abort) more.current = null;
        setLoadingMore(false);
      });
  }, [hasMore, loadingMore, query, search, runs.length, asked]);

  return {
    /** The archived Runs loaded, the most recently archived first. */
    runs,
    /** How many the filter and the search keep; `null` before the first answer. */
    total,
    /** How many of those are an incomplete archive, from the daemon (the list is paged). */
    incomplete: loaded.incomplete,
    /** `total` answers the query as it stands, the search being typed included. */
    upToDate: loaded.total !== null && loaded.asked === archivedQueryString(query, { offset: 0, limit: 0 }),
    /** The first page is on its way (the section just opened, the query changed). */
    loading: open && !current && !loaded.failed,
    /** The daemon did not answer the last read. */
    failed: open && loaded.failed,
    loadingMore,
    hasMore,
    loadMore,
  };
}

export type ArchivedRuns = ReturnType<typeof useArchivedRuns>;
