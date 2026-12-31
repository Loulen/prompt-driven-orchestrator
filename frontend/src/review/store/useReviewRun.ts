import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { fetchRunRefs } from "../../run/api/artifacts";
import { fetchRun } from "../../run/api/runs";
import type { ReviewRepos } from "../../shared/generated/ReviewRepos";
import type { RunRefs } from "../../shared/generated/RunRefs";
import { fetchReviewRepos } from "../api/diff";
import type { RunState } from "../../shared/generated/RunState";
import {
  defaultPair,
  deliverySignature,
  hasExplicitPair,
  pairFromSearch,
  reconcilePair,
  repoFromSearch,
  reviewUrl,
} from "../../run/model/runRefs";
import type { RefPair } from "../../run/model/runRefs";
import { allSeen, readSeen, writeSeen } from "../model/seen";

/**
 * The Run the Review page reads (#749): its state, its refs, and the pair of
 * refs on display — from the URL, else the daemon's default (#835: fork →
 * worktree while the Run's worktree exists, fork → tip after), validated once
 * the refs are known (a bad ref falls back with a notice), followed on
 * back/forward. Opening the page marks every reply of the Run seen for this
 * browser: that is what clears the Diff tab's unread badge.
 *
 * CORE-384: the Review covers each writable repository of the Run — the
 * primary and the writable secondaries (`repos`). `repo` is the one on display
 * (`?repo=<alias>`, absent for the primary); its refs are its own, and
 * choosing another one shows that repository's default pair.
 */
export function useReviewRun(runId: string) {
  const [run, setRunState] = useState<RunState | null>(null);
  const [runError, setRunError] = useState<string | null>(null);
  const [refs, setRefs] = useState<RunRefs | null>(null);
  // #835: until the refs are in, the URL pair is read against the fallback;
  // the diff waits for the refs so a URL with no pair loads the real default
  // once, not tip then worktree.
  const [refsSettled, setRefsSettled] = useState(false);
  const urlExplicit = useRef(hasExplicitPair(window.location.search));
  const [pair, setPairState] = useState<RefPair>(() => pairFromSearch(window.location.search));
  const [repo, setRepo] = useState<string | null>(() => repoFromSearch(window.location.search));
  const [repos, setRepos] = useState<ReviewRepos | null>(null);
  const repoRef = useRef(repo);
  useEffect(() => {
    repoRef.current = repo;
  }, [repo]);
  const [notice, setNotice] = useState<string | null>(null);
  const [reloadTick, setReloadTick] = useState(0);
  const openedSeenWritten = useRef(false);
  const runRef = useRef<RunState | null>(null);
  /** The delivery signature when the displayed diff was loaded — "tip moved" compares against it. */
  const sigAtLoad = useRef<string | null>(null);
  const pairRef = useRef(pair);
  useEffect(() => {
    pairRef.current = pair;
  }, [pair]);

  /** The Run as last fetched, for the render and for the callbacks. */
  const setRun = useCallback((r: RunState) => {
    runRef.current = r;
    setRunState(r);
  }, []);

  useEffect(() => {
    let stale = false;
    fetchRun(runId)
      .then((r) => {
        if (stale) return;
        setRun(r);
        // The signature at first sight, if the diff loaded before the Run did.
        if (sigAtLoad.current === null) sigAtLoad.current = deliverySignature(r.nodes);
      })
      .catch((e: unknown) => {
        // A reload that fails leaves the Run on screen (CORE-725): its diff says why.
        if (!stale && runRef.current === null) setRunError(e instanceof Error ? e.message : String(e));
      });
    return () => {
      stale = true;
    };
  }, [runId, reloadTick, setRun]);

  // CORE-383: the refs and the repositories are read once the Run says it has a
  // repository — a Run sans dépôt would refuse both (`409`), it has nothing to
  // pick from. `null` until the Run is in.
  const hasRepo = run === null ? null : run.no_repo !== true;
  useEffect(() => {
    if (!hasRepo) return;
    let stale = false;
    fetchRunRefs(runId, ...(repo ? [repo] : []))
      .then((r) => {
        if (stale) return;
        setRefs(r);
        // No pair in the URL: follow the daemon's default (#835).
        if (!urlExplicit.current) setPairState(defaultPair(r));
        setRefsSettled(true);
      })
      .catch(() => {
        // The pickers show ids; the diff loads with the URL pair anyway.
        if (!stale) setRefsSettled(true);
      });
    return () => {
      stale = true;
    };
  }, [runId, repo, reloadTick, hasRepo]);

  // The repositories the Review covers, and their counts (CORE-384).
  const commentCount = run?.review_comments?.length ?? 0;
  useEffect(() => {
    if (!hasRepo) return;
    let stale = false;
    fetchReviewRepos(runId)
      .then((r) => {
        if (!stale) setRepos(r);
      })
      .catch(() => {
        // Without the list, no selector: the page reviews the repository it shows.
      });
    return () => {
      stale = true;
    };
  }, [runId, reloadTick, commentCount, hasRepo]);

  useEffect(() => {
    if (run) document.title = `Review · ${run.pipeline_name} · ${runId}`;
  }, [run, runId]);

  // Opening the Review clears the Diff tab's unread badge (spec): every reply of
  // the Run counts as seen for this browser from now on. The `seen` snapshot the
  // dots read against stays what it was at open, so the page still points at
  // what is new.
  useEffect(() => {
    if (!run || openedSeenWritten.current) return;
    openedSeenWritten.current = true;
    writeSeen(runId, allSeen(run.review_comments, readSeen(runId)));
  }, [run, runId]);

  // Validate the URL pair once the refs are known; a bad ref falls back with a notice.
  const reconciledFor = useRef<RunRefs | null>(null);
  const defaults = useMemo(() => defaultPair(refs), [refs]);
  useEffect(() => {
    if (!refs || reconciledFor.current === refs) return;
    reconciledFor.current = refs;
    const { pair: next, notice: n } = reconcilePair(pairRef.current, refs);
    if (n) {
      setNotice(n);
      setPairState(next);
      window.history.replaceState(null, "", reviewUrl(runId, next, defaultPair(refs), repoRef.current));
    }
  }, [refs, runId]);

  /** The operator picked a pair: it becomes explicit, and the URL says it. */
  const choosePair = useCallback(
    (next: RefPair) => {
      urlExplicit.current = true;
      setPairState(next);
      setNotice(null);
      window.history.replaceState(null, "", reviewUrl(runId, next, defaults, repoRef.current));
    },
    [runId, defaults],
  );
  /**
   * The operator picked a repository (CORE-384): its refs load, and its
   * default pair shows — or `pair`, when a comment of that repository is
   * being followed there.
   */
  const chooseRepo = useCallback(
    (next: string | null, nextPair?: RefPair) => {
      if (next === repoRef.current && !nextPair) return;
      urlExplicit.current = !!nextPair;
      repoRef.current = next;
      setRepo(next);
      // The diff waits for the new repository's refs.
      setRefs(null);
      setRefsSettled(false);
      setNotice(null);
      if (nextPair) setPairState(nextPair);
      // A followed pair is spelled out; otherwise the repository's default is the short link.
      window.history.replaceState(null, "", reviewUrl(runId, nextPair, nextPair ? { from: "", to: "" } : undefined, next));
    },
    [runId],
  );
  useEffect(() => {
    const onPop = () => {
      urlExplicit.current = hasExplicitPair(window.location.search);
      setRepo(repoFromSearch(window.location.search));
      setPairState(pairFromSearch(window.location.search, defaults));
    };
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, [defaults]);

  /** Fetch the Run again (after a gesture — the WebSocket refresh lands anyway). */
  const refreshRun = useCallback(async () => {
    try {
      setRun(await fetchRun(runId));
    } catch {
      // The WebSocket refresh lands anyway.
    }
  }, [runId, setRun]);

  return {
    run,
    runRef,
    setRun,
    refreshRun,
    runError,
    refs,
    refsSettled,
    pair,
    pairRef,
    choosePair,
    repo,
    repos,
    chooseRepo,
    defaults,
    notice,
    setNotice,
    reloadTick,
    reload: () => {
      setReloadTick((t) => t + 1);
      // The diff waits for the refs: the pair on display may be gone since.
      if (hasRepo) setRefsSettled(false);
    },
    sigAtLoad,
  };
}
