import { useCallback, useEffect, useRef, useState } from "react";
import { fetchTranscriptPage } from "../api/transcript";
import type { TranscriptOrder } from "../../lib/uiPrefs";
import { useArchivedSinceLoad } from "./runsList/archivedSinceLoad";
import {
  EMPTY_TRANSCRIPT,
  hasPending,
  leftBehind,
  loadedEnd,
  mergeCounts,
  mergePage,
  newerRemaining,
  olderPage,
  refreshFrom,
  type TranscriptView,
} from "../model/transcript";

/** Entries per page. */
export const TRANSCRIPT_PAGE = 50;
/** How often a live iteration's transcript is re-read, in ms. */
export const TRANSCRIPT_POLL_MS = 2000;
/** How many more times an iteration that just ended is re-read while a call has no answer. */
const SETTLE_READS = 5;

/** What a read folds into the view: its entries, only its counts, or — the
 *  first read of a view shown newest first — its entries when they reach the
 *  end, else only the counts (the tail is read next). A whole page rather
 *  than one entry: the transcripts that fit in one page, most of them, take a
 *  single read. `call` reads one tool call again, beside any other read. */
type ReadMode = "page" | "counts" | "head" | "call";

/**
 * A node iteration's transcript, loaded page by page, never whole:
 *
 * - oldest first: the first page on mount, the next one on `loadMore`;
 * - newest first: the first read learns the counts (and is the whole
 *   transcript when it fits one page), then the last page, then the older
 *   ones on `loadMore`.
 *
 * While the iteration is `live`, it reads what the session appends (and the
 * results of the tool calls still running), never the whole transcript again.
 * Ended with a call still without an answer, it reads a few more times.
 * Past the loaded entries, a live read only updates the counts: the reader
 * loads the rest by scrolling.
 *
 * One hook per node iteration and order: its caller remounts it (a `key`)
 * when the node, the iteration or the order changes.
 *
 * The Run archived under the reader's eyes: the daemon now reads the
 * Transcript gardé, its secrets masked. The view starts over from it, so the
 * entries read before do not stay on screen in clear.
 */
export function useTranscript(
  runId: string,
  nodeId: string,
  iter: number,
  live: boolean,
  order: TranscriptOrder = "oldest-first",
) {
  const [view, setView] = useState<TranscriptView>(EMPTY_TRANSCRIPT);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const viewRef = useRef(view);
  useEffect(() => {
    viewRef.current = view;
  }, [view]);
  const busy = useRef(false);
  // Bumped when the view starts over: a read begun before it is dropped.
  const generation = useRef(0);
  const archived = useArchivedSinceLoad(runId);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const read = useCallback(
    async (after: number, limit: number, mode: ReadMode = "page") => {
      const beside = mode === "call";
      if (busy.current && !beside) return;
      if (!beside) busy.current = true;
      const gen = generation.current;
      try {
        const page = await fetchTranscriptPage(runId, nodeId, iter, after, limit);
        if (!mounted.current || gen !== generation.current) return;
        setView((v) => {
          const whole = mode === "page" || beside || (mode === "head" && page.next == null);
          const next = whole ? mergePage(v, after, page) : mergeCounts(v, page);
          viewRef.current = next;
          return next;
        });
        setLoaded(true);
        setError(null);
      } catch (e) {
        if (!mounted.current || gen !== generation.current) return;
        setError(e instanceof Error ? e.message : "cannot read the transcript");
        setLoaded(true);
      } finally {
        if (!beside && gen === generation.current) busy.current = false;
      }
    },
    [runId, nodeId, iter],
  );

  // The first read; again from scratch once the Run is archived.
  const readSince = useRef(archived);
  useEffect(() => {
    if (readSince.current !== archived) {
      readSince.current = archived;
      generation.current += 1;
      busy.current = false;
      viewRef.current = EMPTY_TRANSCRIPT;
      setView(EMPTY_TRANSCRIPT);
      setLoaded(false);
      setError(null);
    }
    void read(0, TRANSCRIPT_PAGE, order === "newest-first" ? "head" : "page");
  }, [read, order, archived]);

  const loadOlder = useCallback(() => {
    const at = olderPage(viewRef.current, TRANSCRIPT_PAGE);
    if (at) void read(at.after, at.limit);
  }, [read]);

  // Newest first: a transcript longer than one page shows its tail first —
  // read as soon as the counts are known (and again if a live read took the
  // turn).
  useEffect(() => {
    if (order === "newest-first" && loaded && !error && view.entries.length === 0 && view.total > 0) loadOlder();
  }, [order, loaded, error, view, loadOlder]);

  // Which of the calls left behind is read again next.
  const turn = useRef(0);
  const refresh = useCallback(() => {
    if (busy.current) return;
    const v = viewRef.current;
    if (order === "newest-first" && v.entries.length === 0) {
      void read(0, 1, "counts");
      return;
    }
    const from = refreshFrom(v, TRANSCRIPT_PAGE);
    // Newest first, the newest end is always loaded: read on from it, a page
    // per beat when the session writes faster than that.
    if (order === "oldest-first" && from >= loadedEnd(v) && newerRemaining(v) > 0) void read(v.total, 1, "counts");
    else void read(from, TRANSCRIPT_PAGE);
    const behind = leftBehind(v, TRANSCRIPT_PAGE);
    if (behind.length > 0) void read(behind[turn.current++ % behind.length], 1, "call");
  }, [read, order]);

  // Live: re-read on a cadence. An iteration that settles under the reader's
  // eyes gets one last read, for what landed as it ended, then a few more while
  // a call has no answer: the last one may land seconds after the end.
  const wasLive = useRef(live);
  useEffect(() => {
    const settled = wasLive.current && !live;
    wasLive.current = live;
    if (settled) refresh();
    if (!live && !settled) return;
    let left = live ? Infinity : SETTLE_READS;
    const timer = window.setInterval(() => {
      if (!live && (left === 0 || !hasPending(viewRef.current))) return window.clearInterval(timer);
      left -= 1;
      refresh();
    }, TRANSCRIPT_POLL_MS);
    return () => window.clearInterval(timer);
  }, [live, refresh]);

  const loadNewer = useCallback(() => {
    const v = viewRef.current;
    if (newerRemaining(v) > 0) void read(loadedEnd(v), TRANSCRIPT_PAGE);
  }, [read]);

  /** The next page away from the end the tab opened on. */
  const loadMore = order === "newest-first" ? loadOlder : loadNewer;

  return { view, loaded, error, loadMore, loadOlder, loadNewer };
}
