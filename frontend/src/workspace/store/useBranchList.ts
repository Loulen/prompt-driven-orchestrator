import { useCallback, useRef, useState } from "react";
import { fastForwardBranch, fetchRemotes, listBranches } from "../api/repos";
import type { BranchFetchError } from "../../shared/generated/BranchFetchError";
import type { BranchList } from "../../shared/generated/BranchList";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";
import type { UnreadRemote } from "../../shared/generated/UnreadRemote";
import type { FastForwardOutcome } from "../model/branches";

/**
 * The repository of a branch verb, then the branch its Projet fixes when it
 * fixes one (the daemon reads the default branche source from it).
 */
function listOf(repoPath: string, fixed: string | undefined) {
  return fixed ? listBranches(repoPath, fixed) : listBranches(repoPath);
}

function fetchOf(repoPath: string, fixed: string | undefined) {
  return fixed ? fetchRemotes(repoPath, fixed) : fetchRemotes(repoPath);
}

/**
 * One repo's branches and the freshness of the numbers on them (#802, ADR-0070).
 *
 * Shared by the primary field (`useLaunchTargets`) and every secondary row
 * (`SecondaryRepoRow`), for the reason #571 spelled out when `pickDefaultBranch`
 * was extracted: two copies of branch logic drift, and the drift only shows up
 * when someone launches from the wrong ref. The race rules below are subtle
 * enough that owning them twice would be a promise to get one of them wrong.
 *
 * Two rules the call sites must not have to remember:
 *
 * 1. **The fetch never blocks.** `load` resolves as soon as the LIST is in; the
 *    fetch lands later, in place. Nor does the list block the verdict any more
 *    (CORE-515): `useRepoValidation` fires `load` without awaiting it.
 * 2. **A fetch result outranks a plain list result for the same repo.** The two
 *    are started together and answer in either order; the fetch returns the same
 *    list *refreshed*, so letting a late `listBranches` land on top would put the
 *    pre-fetch écart back on screen — the exact staleness this feature removes.
 */
export function useBranchList() {
  const [branches, setBranches] = useState<BranchRef[]>([]);
  const [loading, setLoading] = useState(false);
  const [lastFetchAt, setLastFetchAt] = useState<string | null>(null);
  const [fetchError, setFetchError] = useState<BranchFetchError | null>(null);
  /** The remotes the last fetch could not read, when the repo has several. */
  const [unreadRemotes, setUnreadRemotes] = useState<UnreadRemote[]>([]);
  const [fetching, setFetching] = useState(false);
  // The default branche source the daemon reads beside the list (ADR-0117): the remote's default,
  // the branch the Projet fixes, or the local HEAD without a remote.
  const [defaultSource, setDefaultSource] = useState<DefaultSource | null>(null);

  /**
   * Which repo the answers on screen belong to. A fetch takes seconds and the
   * user can change repo meanwhile, so every async result is checked against
   * this before it lands: a late answer about the PREVIOUS repo overwriting the
   * current one is the multi-repo shape of the #454 stale-branch bug.
   */
  const currentRepo = useRef("");
  /** Whether a fetch has already landed for `currentRepo` — see rule 2 above. */
  const fetchLanded = useRef(false);
  /** The branch the Projet fixes for `currentRepo`, sent with every verb. */
  const currentFixed = useRef<string | undefined>(undefined);

  const clear = useCallback(() => {
    currentRepo.current = "";
    fetchLanded.current = false;
    currentFixed.current = undefined;
    setBranches([]);
    setLastFetchAt(null);
    setFetchError(null);
    setUnreadRemotes([]);
    setFetching(false);
    setLoading(false);
    setDefaultSource(null);
  }, []);

  /**
   * Which verb an incoming list came from. Four, because they differ on the two
   * questions that decide whether a late answer may overwrite the screen:
   *
   * - `list` — the initial `GET /repos/branches`, may be superseded (see rule 2 of
   *   the header);
   * - `fetch` — the only verb that may write the fetch VERDICT;
   * - `fast-forward` — read after the move, so it outranks a plain list in the air,
   *   but it made no remote attempt, so its unfailing `fetch_error: null` says
   *   nothing about whether the last fetch worked and must not erase one;
   * - `reread` — the same GET as `list`, asked deliberately and later (#803), so it
   *   is NOT superseded by an older fetch; it makes no remote attempt either, and so
   *   is just as forbidden from speaking for the fetch.
   */
  type ListSource = "list" | "fetch" | "fast-forward" | "reread";

  const apply = useCallback((repoPath: string, list: BranchList, from: ListSource) => {
    if (currentRepo.current !== repoPath) return false;
    if (from === "list" && fetchLanded.current) return false;
    setBranches(list.branches);
    setLastFetchAt(list.last_fetch_at);
    // A daemon older than the default branche source omits it: keep none.
    setDefaultSource(list.default_source ?? null);
    // Only a FETCH may write the fetch verdict. The other two make no attempt, so
    // their unfailing `fetch_error: null` is not a success — and letting one land
    // would erase a real failure whenever it answered second, turning "gap unknown"
    // back into numbers presented as current.
    if (from === "fetch") {
      fetchLanded.current = true;
      setFetchError(list.fetch_error);
      setUnreadRemotes(list.unread_remotes ?? []);
    }
    return true;
  }, []);

  /**
   * Fetch this repo's remotes and refresh the list in place. Never blocking,
   * never destructive: a failure only sets `fetchError`, so the list, the
   * selection and Launch all stay exactly as they were (ADR-0070 §1).
   */
  const sync = useCallback(
    async (repoPath: string): Promise<BranchList | null> => {
      setFetching(true);
      try {
        const list = await fetchOf(repoPath, currentFixed.current);
        return apply(repoPath, list, "fetch") ? list : null;
      } catch (e) {
        // The request itself failed (daemon down, repo refused). Same contract as
        // a named fetch failure: say the écart is unknown, change nothing else.
        if (currentRepo.current === repoPath) {
          setFetchError({
            kind: "failed",
            message: e instanceof Error ? e.message : String(e),
          });
          setUnreadRemotes([]);
        }
        return null;
      } finally {
        if (currentRepo.current === repoPath) setFetching(false);
      }
    },
    [apply],
  );

  /**
   * Load `repoPath`'s branches AND fetch its remotes, in parallel. Resolves with
   * the first of the two lists to land for this repo (or `null` if both failed or
   * were superseded) so the caller can seed its selection from it: a fetch that
   * answers before the plain list fills the field, and seeds it, at once.
   */
  const load = useCallback(
    (repoPath: string, fixed?: string): Promise<BranchList | null> => {
      // Another repo's list must not sit under this one while it loads: the field
      // then reads "Loading branches…" instead of offering branches it lacks.
      if (currentRepo.current !== repoPath) {
        setBranches([]);
        setDefaultSource(null);
        setLastFetchAt(null);
      }
      currentRepo.current = repoPath;
      currentFixed.current = fixed;
      fetchLanded.current = false;
      setLoading(true);
      setFetchError(null);
      setUnreadRemotes([]);
      // Fired, not awaited: the list is what the user needs now; the refreshed
      // numbers land a beat later, in place.
      const fetched = sync(repoPath);
      const listed = listOf(repoPath, fixed).then(
        (list) => (apply(repoPath, list, "list") ? list : null),
        () => {
          // A failed list empties nothing a fetch already filled.
          if (currentRepo.current === repoPath && !fetchLanded.current) setBranches([]);
          return null;
        },
      );
      return new Promise<BranchList | null>((resolve) => {
        let pending = 2;
        const settle = (list: BranchList | null) => {
          pending -= 1;
          if (!list && pending > 0) return;
          if (currentRepo.current === repoPath) setLoading(false);
          resolve(currentRepo.current === repoPath ? list : null);
        };
        void fetched.then(settle);
        void listed.then(settle);
      });
    },
    [sync, apply],
  );

  /** The sync popover's explicit refetch, on the repo currently displayed. */
  const refetch = useCallback(() => {
    if (currentRepo.current) void sync(currentRepo.current);
  }, [sync]);

  /**
   * Re-read the list from local refs, without touching the network (#803).
   *
   * The écart the popover shows decides whether a button that MOVES A BRANCH is
   * offered, and refs move outside PDO: a commit made in a terminal while the form
   * sits open turns "1 behind, 0 ahead" into a divergence with nothing on screen
   * saying so — and the fast-forward stays on offer for a branch that can no longer
   * take one (found by the #803 Feature Path). Both numbers are one local read away.
   *
   * A failure keeps what is on screen: this refreshes an answer we already have, so
   * losing it to a transient error would be a downgrade, not a correction. And it
   * never writes the fetch verdict — nothing was fetched.
   */
  const reread = useCallback(() => {
    const repoPath = currentRepo.current;
    if (!repoPath) return;
    void listOf(repoPath, currentFixed.current)
      .then((list) => apply(repoPath, list, "reread"))
      .catch(() => {});
  }, [apply]);

  /**
   * Fast-forward a local branch of the repo currently displayed (#803, ADR-0070 §2).
   *
   * Three rules the popover does not have to remember:
   *
   * 1. **One in flight per repo.** A second click while the first POST is out is
   *    dropped rather than queued: the daemon would answer the second with
   *    `up_to_date`, and a refusal for a click that did exactly what was asked is a
   *    lie about the repository.
   * 2. **The refreshed list lands from BOTH arms.** The 200 and the 409 carry the
   *    same shape, and a refusal is as good a reason to update the numbers as a
   *    success — it is what lets the `up_to_date`/`no_upstream` races self-heal into
   *    the matching #802 state instead of an error card.
   * 3. **A late answer about the PREVIOUS repo is dropped**, like every other
   *    async result here (`apply` owns that check).
   *
   * The refreshed list lands as `fast-forward`, not `fetch`: it was read AFTER the
   * move, so it outranks any plain list still in the air (rule 2 of this hook's
   * header), but it made no remote attempt and so may not speak for the fetch.
   */
  const ffInFlight = useRef(false);
  const fastForward = useCallback(
    async (branch: string): Promise<FastForwardOutcome | null> => {
      const repoPath = currentRepo.current;
      if (!repoPath || ffInFlight.current) return null;
      ffInFlight.current = true;
      try {
        const outcome = await (currentFixed.current
          ? fastForwardBranch(repoPath, branch, currentFixed.current)
          : fastForwardBranch(repoPath, branch));
        if (outcome.kind === "done") apply(repoPath, outcome.list, "fast-forward");
        else if (outcome.kind === "refused" && outcome.list) {
          apply(repoPath, outcome.list, "fast-forward");
        }
        return outcome;
      } finally {
        ffInFlight.current = false;
      }
    },
    [apply],
  );

  return {
    branches,
    defaultSource,
    loading,
    lastFetchAt,
    fetchError,
    unreadRemotes,
    fetching,
    load,
    refetch,
    reread,
    fastForward,
    clear,
  };
}
