import { useEffect, useMemo, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import type { RunState } from "../../shared/generated/RunState";
import type { StructuredDiff } from "../../shared/generated/StructuredDiff";
import { DEFAULT_FROM, deliverySignature } from "../../run/model/runRefs";
import type { RefPair } from "../../run/model/runRefs";
import { fetchReviewComments } from "../api/comments";
import { fetchRunStructuredDiff } from "../api/diff";
import { mappingsOnShown, remapSummary, sentEntriesForPair } from "../model/entries";
import type { MappingMap } from "../model/entries";

/**
 * The loaded diff, tagged with the key it was fetched for
 * (`repo|from|to|reloadTick`): another pair *is* the loading state, another
 * `reloadTick` the reloading one, so no effect ever writes "loading".
 */
export type Load =
  | { kind: "none" }
  /** CORE-383: a Run sans dépôt, nothing to load. */
  | { kind: "no_repo" }
  | { kind: "ready"; key: string; diff: StructuredDiff }
  | { kind: "error"; key: string; message: string; status?: number };

interface Args {
  runId: string;
  run: RunState | null;
  runRef: MutableRefObject<RunState | null>;
  sigAtLoad: MutableRefObject<string | null>;
  pair: RefPair;
  defaults: RefPair;
  reloadTick: number;
  refsSettled: boolean;
  /** CORE-384: the repository on display — a writable secondary's alias, `null` for the primary. */
  repo?: string | null;
  /** CORE-725: a reload failed, the diff it was to replace is still on screen. Keep it stable across renders. */
  onReloadFailed: (message: string) => void;
}

const pairKeyOf = (repo: string | null, from: string, to: string) => `${repo ?? ""}|${from}|${to}`;
/** Whether `load` was fetched for this pair, by any of its reloads. */
const isOf = (load: Load, pairKey: string) => "key" in load && load.key.slice(0, load.key.lastIndexOf("|")) === pairKey;

/**
 * The structured diff of the displayed pair (#748, #749), and the daemon's
 * re-map of every sent comment onto it (#752): once the diff is in, and again
 * whenever a comment or a reply arrives. A mapping belongs to the one loaded
 * diff it was read for: on another, it reads as "not mapped yet". A note says
 * `1 comment moved · 1 outdated` for a few seconds, once per loaded diff.
 *
 * CORE-695: the daemon maps onto the refs as they are now. When they are no
 * longer those of the diff on screen, the comments keep their place
 * (`mappingsOnShown`) and `tipMoved` offers the reload.
 *
 * CORE-725: a reload of the same pair leaves the diff on screen until the new
 * one is in (`reloading`); one that fails leaves it there for good.
 */
export function useReviewDiff({ runId, run, runRef, sigAtLoad, pair, defaults, reloadTick, refsSettled, repo = null, onReloadFailed }: Args) {
  const [load, setLoad] = useState<Load>({ kind: "none" });
  /** What `load` is, for the answers that come later. */
  const loadRef = useRef(load);
  const [failedReload, setFailedReload] = useState<string | null>(null);
  const [tipMoved, setTipMoved] = useState(false);
  /** The last mapping taken, and the loaded diff it is for. */
  const [mappings, setMappings] = useState<{ on: Load; map: MappingMap } | null>(null);
  const mappingsRef = useRef(mappings);
  /** The comments that existed when the diff on screen arrived. */
  const atLoadRef = useRef<ReadonlySet<string>>(new Set());
  /** The loaded diff whose re-map the note already told. */
  const notedRef = useRef<Load | null>(null);
  const [remapNote, setRemapNote] = useState<string | null>(null);
  const remapTimer = useRef<number | undefined>(undefined);
  /** The displayed files' paths, in diff order — the page keeps it current. */
  const pathOrderRef = useRef<string[]>([]);
  /** Called right before another diff takes the place of the one on screen — the page sets it. */
  const beforeShowRef = useRef<() => void>(() => {});

  const isArchived = run?.status === "archived";
  // CORE-383: a Run sans dépôt has no branch: nothing to fetch, the page says so.
  const noRepo = run?.no_repo === true;
  const sameRef = pair.from === pair.to;
  const { from: pairFrom, to: pairTo } = pair;
  const pairKey = pairKeyOf(repo, pairFrom, pairTo);
  const loadKey = `${pairKey}|${reloadTick}`;
  const { from: defaultFrom, to: defaultTo } = defaults;
  useEffect(() => {
    if (isArchived || noRepo || sameRef || !refsSettled) return;
    let stale = false;
    const settle = (next: Load) => {
      beforeShowRef.current();
      loadRef.current = next;
      setLoad(next);
    };
    // The daemon's own default source is the fork point: the remote branche
    // source (`upstream`), the page's default when the Run has one, is named.
    const query =
      pairFrom === defaultFrom && pairFrom === DEFAULT_FROM && pairTo === defaultTo
        ? undefined
        : { from: pairFrom, to: pairTo };
    fetchRunStructuredDiff(runId, query, ...(repo ? [repo] : []))
      .then((d) => {
        if (stale) return;
        sigAtLoad.current = runRef.current ? deliverySignature(runRef.current.nodes) : null;
        setTipMoved(false);
        atLoadRef.current = new Set((runRef.current?.review_comments ?? []).map((c) => c.id));
        settle({ kind: "ready", key: loadKey, diff: d });
      })
      .catch((e: unknown) => {
        if (stale) return;
        const status = (e as { status?: number })?.status;
        const message = e instanceof Error ? e.message : String(e);
        if (loadRef.current.kind === "ready" && isOf(loadRef.current, pairKey)) {
          setFailedReload(loadKey);
          onReloadFailed(message);
        } else settle({ kind: "error", key: loadKey, message, status });
      });
    return () => {
      stale = true;
    };
  }, [runId, repo, pairFrom, pairTo, pairKey, loadKey, onReloadFailed, isArchived, noRepo, sameRef, refsSettled, defaultFrom, defaultTo, runRef, sigAtLoad]);
  /** What the pair has: its last loaded diff, the error of this load, or nothing yet; a Run sans dépôt, none ever. */
  const current = useMemo<Load>(
    () =>
      noRepo
        ? { kind: "no_repo" }
        : (load.kind === "ready" && isOf(load, pairKey)) || (load.kind === "error" && load.key === loadKey)
          ? load
          : { kind: "none" },
    [load, loadKey, pairKey, noRepo],
  );
  const reloadFailed = failedReload === loadKey;
  const reloading = !isArchived && current.kind === "ready" && current.key !== loadKey && !reloadFailed;

  /** The comments and how many replies each has: what asks for another read of them. */
  const commentsSig = (run?.review_comments ?? []).map((c) => `${c.id}:${c.replies?.length ?? 0}`).join(",");
  /** The diff on screen, never the one still loading: comments are mapped onto what is read. */
  const shownDiff = current.kind === "ready" ? current : null;
  useEffect(() => {
    if (shownDiff === null || !commentsSig) return;
    let stale = false;
    const pair = { from: pairFrom, to: pairTo, ...(repo ? { repo } : {}) };
    fetchReviewComments(runId, pair)
      .then((res) => {
        // `loadRef` too: the next diff may be in, and not rendered yet.
        if (stale || loadRef.current !== shownDiff) return;
        const held = mappingsRef.current?.on === shownDiff ? mappingsRef.current.map : undefined;
        const { map, current: isCurrent, moved } = mappingsOnShown(shownDiff.diff, res, held, atLoadRef.current);
        mappingsRef.current = { on: shownDiff, map };
        setMappings(mappingsRef.current);
        if (moved) setTipMoved(true);
        if (!isCurrent || notedRef.current === shownDiff) return;
        const summary = remapSummary(sentEntriesForPair(res.comments, pair, map, pathOrderRef.current));
        if (summary) {
          notedRef.current = shownDiff;
          setRemapNote(summary);
          window.clearTimeout(remapTimer.current);
          remapTimer.current = window.setTimeout(() => setRemapNote(null), 5000);
        }
      })
      .catch(() => {
        // Without an answer the comments stay where they are: held, or as written.
      });
    return () => {
      stale = true;
    };
  }, [runId, repo, pairFrom, pairTo, shownDiff, commentsSig]);
  const activeMappings = mappings !== null && mappings.on === shownDiff ? mappings.map : undefined;
  useEffect(() => () => window.clearTimeout(remapTimer.current), []);

  return { shown: current, reloading, reloadFailed, isArchived, sameRef, tipMoved, setTipMoved, activeMappings, remapNote, pathOrderRef, beforeShowRef };
}
