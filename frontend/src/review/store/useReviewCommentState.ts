import { useCallback, useEffect, useRef, useState } from "react";
import type { ReviewComment } from "../../shared/generated/ReviewComment";
import { foldChoice, isFolded } from "../model/commentStatus";
import type { FoldChoice } from "../model/commentStatus";
import { SHOW_OUTDATED_KEY } from "../model/entries";
import { readDrafts, writeDrafts } from "../model/drafts";
import type { ReviewDraft } from "../model/drafts";
import { readSeen } from "../model/seen";
import type { SeenMap } from "../model/seen";

const SHOW_RESOLVED_KEY = "pdo.review.showResolved";

/** A remembered boolean toggle of this browser (on by default). */
function useStoredToggle(key: string): [boolean, () => void] {
  const [on, setOn] = useState<boolean>(() => {
    try {
      return localStorage.getItem(key) !== "false";
    } catch {
      return true;
    }
  });
  const toggle = () => {
    setOn((v) => {
      try {
        localStorage.setItem(key, String(!v));
      } catch {
        // Remembered for the session only.
      }
      return !v;
    });
  };
  return [on, toggle];
}

/**
 * What the Review page keeps about its comments (#750, #751, #752): the drafts
 * of this browser (localStorage per Run), the one opened for edit (its text on
 * screen is `useReviewBoxes`'), the comments folded or unfolded by hand, the ones travelling in a send, the Resolve / Reopen in flight,
 * what this browser had seen BEFORE the page opened (the unread dots read
 * against it), the eye toggles (resolved, outdated), the `c` / `C` cursor and
 * the toast.
 */
export function useReviewCommentState(runId: string) {
  const [drafts, setDrafts] = useState<ReviewDraft[]>(() => readDrafts(runId));
  const currentDrafts = useRef(drafts);
  const [editingKey, setEditingKey] = useState<string | null>(null);
  const [folds, setFolds] = useState<ReadonlyMap<string, FoldChoice>>(() => new Map());
  const [sendingKeys, setSendingKeys] = useState<ReadonlySet<string>>(() => new Set());
  const [startingManager, setStartingManager] = useState(false);
  const [toast, setToast] = useState<{ text: string; error?: boolean } | null>(null);
  const [commentCursor, setCommentCursor] = useState(-1);
  const toastTimer = useRef<number | undefined>(undefined);
  const [seen, setSeen] = useState<SeenMap>(() => readSeen(runId));
  const [showResolved, toggleShowResolved] = useStoredToggle(SHOW_RESOLVED_KEY);
  const [showOutdated, toggleShowOutdated] = useStoredToggle(SHOW_OUTDATED_KEY);
  const [deciding, setDeciding] = useState<ReadonlySet<string>>(() => new Set());

  const showToast = useCallback((text: string, error = false) => {
    setToast({ text, error });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), error ? 6000 : 3600);
  }, []);
  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

  /**
   * The only way to change the drafts (CORE-703): from their present content,
   * never from a list read in an earlier render. Returns the new list.
   */
  const changeDrafts = useCallback(
    (change: (current: ReviewDraft[]) => ReviewDraft[]): ReviewDraft[] => {
      const next = change(currentDrafts.current);
      currentDrafts.current = next;
      setDrafts(next);
      writeDrafts(runId, next);
      return next;
    },
    [runId],
  );
  /** The header's click: the choice outlives the card, which the diff view mounts again (CORE-725). */
  const toggleFold = useCallback((c: ReviewComment, outdated: boolean) => {
    setFolds((cur) => new Map(cur).set(c.id, foldChoice(c, !isFolded(cur.get(c.id), c, outdated))));
  }, []);

  return {
    drafts,
    changeDrafts,
    folds,
    toggleFold,
    editingKey,
    setEditingKey,
    sendingKeys,
    setSendingKeys,
    startingManager,
    setStartingManager,
    toast,
    showToast,
    commentCursor,
    setCommentCursor,
    seen,
    setSeen,
    showResolved,
    toggleShowResolved,
    showOutdated,
    toggleShowOutdated,
    deciding,
    setDeciding,
  };
}

export type ReviewCommentState = ReturnType<typeof useReviewCommentState>;
