import { useEffect, useRef } from "react";
import type { RefPair } from "../../run/model/runRefs";
import type { ReviewRepos } from "../../shared/generated/ReviewRepos";
import { repoOf } from "../model/drafts";
import type { Anchor, ReviewDraft, ReviewScope } from "../model/drafts";
import { isMultiRepo, repoName } from "../model/repos";
import type { Load } from "./useReviewDiff";

interface Args {
  /** The repository on display, `null` for the primary. */
  repo: string | null;
  pair: RefPair;
  repos: ReviewRepos | null;
  shown: Load;
  jumpTo: (anchor: Anchor) => void;
  setRepo: (next: string | null, nextPair?: RefPair) => void;
  setPair: (next: RefPair) => void;
}

/**
 * Following a comment or a draft where it lives (CORE-384): its repository and
 * its pair open first, and the line is reached once **that** diff is on
 * display — never on a fixed delay.
 */
export function useReviewFollow({ repo, pair, repos, shown, jumpTo, setRepo, setPair }: Args) {
  const pending = useRef<{ scope: ReviewScope; anchor: Anchor } | null>(null);
  useEffect(() => {
    const p = pending.current;
    if (!p || shown.kind === "none") return;
    // Whatever diff lands next settles it: the one followed (jump there), an error,
    // or another one the operator picked meanwhile — no stale jump later.
    pending.current = null;
    const there = repoOf(p.scope) === repo && p.scope.from === pair.from && p.scope.to === pair.to;
    if (there && shown.kind === "ready") jumpTo(p.anchor);
  }, [shown, repo, pair.from, pair.to, jumpTo]);

  /** Show `anchor` in `target` (a repository, `null` for the primary) on `refPair`. */
  const follow = (target: string | null, refPair: RefPair, anchor: Anchor) => {
    if (target === repo && refPair.from === pair.from && refPair.to === pair.to) {
      jumpTo(anchor);
      return;
    }
    pending.current = { scope: { ...refPair, repo: target }, anchor };
    if (target !== repo) setRepo(target, refPair);
    else setPair(refPair);
  };
  const jumpToDraft = (d: ReviewDraft) => follow(repoOf(d), { from: d.from, to: d.to }, d);
  /** The name of a draft's repository when it is not the one on display — what its send chip shows. */
  const otherRepoOf = isMultiRepo(repos)
    ? (d: ReviewDraft) => (repoOf(d) !== repo ? repoName(repos, repoOf(d)) : null)
    : undefined;
  return { follow, jumpToDraft, otherRepoOf };
}
