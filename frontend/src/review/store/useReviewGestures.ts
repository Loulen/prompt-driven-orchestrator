import { useCallback, useMemo, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import type { ReviewComment } from "../../shared/generated/ReviewComment";
import type { RunState } from "../../shared/generated/RunState";
import { reopenReviewComment, resendReviewComments, resolveReviewComment, sendReviewComments } from "../api/comments";
import { authorLabel, isFolded, lostCommentIds, plural } from "../model/commentStatus";
import { addDraft, dropSent, removeDrafts, toSendInputs, updateDraft, wipKey, writeWip } from "../model/drafts";
import type { Anchor, ReviewDraft } from "../model/drafts";
import { markSeen as markSeenIn, readSeen, unreadReplies, writeSeen } from "../model/seen";
import type { ReviewCommentsApi } from "../model/commentsApi";
import type { ReviewBoxes } from "./useReviewBoxes";
import type { ReviewCommentState } from "./useReviewCommentState";
import type { ReviewEntries } from "./useReviewEntries";
import type { ReviewRefusals } from "./useReviewRefusals";
import { errorAlreadyShown } from "../../shared/http/operations";

interface Args {
  runId: string;
  runRef: MutableRefObject<RunState | null>;
  refreshRun: () => Promise<void>;
  state: ReviewCommentState;
  boxes: ReviewBoxes;
  entries: ReviewEntries;
  flashing: ReadonlySet<string>;
  sendDisabledReason: string | null;
  /** CORE-205: the gestures the caller may not make, and why. */
  refusals?: ReviewRefusals;
  jumpTo: (anchor: Anchor) => void;
  /** CORE-239: the Run's sent comments and its `has_manager` (undefined until known). */
  reviewComments?: ReviewComment[];
  managerRunning?: boolean;
}

/**
 * What the operator does with the comments of the Review page (#750, #751):
 * write, edit, delete and send drafts (one message per batch, the manager
 * started on demand; a refused send keeps the drafts), resolve or reopen a
 * sent comment, mark a card seen, jump to the next comment or to the first
 * unread reply. A gesture the caller may not make does nothing (CORE-205):
 * its button stays, greyed, with the refusal's sentence.
 */
export function useReviewGestures({
  runId,
  runRef,
  refreshRun,
  state,
  boxes,
  entries,
  flashing,
  sendDisabledReason,
  refusals,
  jumpTo,
  reviewComments,
  managerRunning,
}: Args) {
  const sendRefused = refusals?.send;
  const resolveOf = refusals?.resolveOf;
  const reopenOf = refusals?.reopenOf;
  const { changeDrafts, showToast, deciding, setDeciding, setSeen, seen } = state;
  const { cycleEntries, unreadComments, pairLabel, writtenOnLabel } = entries;
  const { commentCursor, setCommentCursor, setSendingKeys, setStartingManager, folds, toggleFold } = state;
  const { memory, newBoxes, openNew, openDraft, closeBox } = boxes;

  const jumpComment = useCallback(
    (dir: 1 | -1) => {
      if (cycleEntries.length === 0) return;
      const next = (commentCursor + dir + cycleEntries.length) % cycleEntries.length;
      setCommentCursor(next);
      jumpTo(cycleEntries[next].anchor);
    },
    [cycleEntries, commentCursor, jumpTo, setCommentCursor],
  );

  const markSeen = useCallback(
    (c: ReviewComment) => {
      setSeen((prev) => markSeenIn(prev, c));
      // Storage too: another tab's Diff badge must not keep counting this one.
      writeSeen(runId, markSeenIn(readSeen(runId), c));
    },
    [runId, setSeen],
  );
  /** The bell: jump to the first comment with an unread reply and mark it seen. */
  const jumpUnread = useCallback(() => {
    const target = unreadComments[0];
    if (!target) return;
    jumpTo({ path: target.path, side: target.side, line: target.line });
    markSeen(target);
  }, [unreadComments, jumpTo, markSeen]);

  const decide = useCallback(
    async (c: ReviewComment, verb: "resolve" | "reopen") => {
      if (deciding.has(c.id)) return;
      const refused = verb === "resolve" ? resolveOf?.(c.id) : reopenOf?.(c.id);
      if (refused) {
        showToast(refused, true);
        return;
      }
      setDeciding((d) => new Set([...d, c.id]));
      try {
        const res = await (verb === "resolve" ? resolveReviewComment(runId, c.id) : reopenReviewComment(runId, c.id));
        markSeen(res.comment);
        await refreshRun();
        if (!res.changed) {
          showToast(`${c.id} was already ${verb === "resolve" ? "resolved" : "open"}.`);
        } else if (verb === "resolve") {
          showToast(`${c.id} resolved — collapsed; Reopen stays in its footer.`);
        } else if (c.status === "resolved") {
          showToast(`${c.id} reopened — back to open, the agent sees it in pdo review list.`);
        } else {
          showToast(`${c.id}: proposal declined — the comment stays open for ${authorLabel(res.comment.replies?.at(-1)?.author ?? "agent")}.`);
        }
      } catch (e: unknown) {
        // Its operation already said it (the HTTP client's toast).
        if (!errorAlreadyShown(e)) showToast(`${verb === "resolve" ? "Resolve" : "Reopen"} failed — ${e instanceof Error ? e.message : String(e)}`, true);
      } finally {
        setDeciding((d) => {
          const next = new Set(d);
          next.delete(c.id);
          return next;
        });
      }
    },
    [deciding, runId, markSeen, showToast, refreshRun, setDeciding, resolveOf, reopenOf],
  );

  /**
   * The text typed becomes the text of its draft, for the drafts among `keys`
   * (CORE-703); an emptied editor changes nothing. Returns the drafts.
   */
  const takeTyped = useCallback(
    (keys: string[]): ReviewDraft[] => {
      let drafts = changeDrafts((d) => d);
      for (const draft of drafts.filter((d) => keys.includes(d.key))) {
        const text = memory.get(draft.key)?.text;
        if (!text?.trim() || text === draft.text) continue;
        drafts = changeDrafts((d) => updateDraft(d, draft.key, text));
        writeWip(wipKey(runId, draft, draft), "");
      }
      return drafts;
    },
    [memory, changeDrafts, runId],
  );

  /** The sendings under way, each with the drafts as they left. */
  const batches = useRef<ReviewDraft[][]>([]);
  const setBatches = useCallback(
    (next: ReviewDraft[][]) => {
      batches.current = next;
      setSendingKeys(new Set(next.flat().map((d) => d.key)));
    },
    [setSendingKeys],
  );

  /**
   * Send the drafts `keys`, with the text on screen for the one being edited
   * (CORE-703). A draft leaves only once its own text was sent: what is saved,
   * changed or deleted before the answer keeps its new state. An edit hidden in
   * a folded file is not on screen: the saved text goes, the edit stays a draft.
   */
  const send = useCallback(
    async (keys: string[]) => {
      const why = sendDisabledReason ?? sendRefused;
      if (why) {
        showToast(why, true);
        return;
      }
      const onScreen = keys.filter(memory.isShown);
      const drafts = takeTyped(onScreen);
      // An emptied editor has nothing to send: it stays open, its draft stays as saved.
      const emptied = onScreen.filter((key) => !memory.get(key)?.text.trim());
      const asked = drafts.filter((d) => keys.includes(d.key) && !emptied.includes(d.key));
      for (const d of asked) if (onScreen.includes(d.key)) closeBox(d.key);
      // Already on its way with this very text: its answer is awaited, not sent twice.
      const targets = dropSent(asked, batches.current.flat());
      if (targets.length === 0) return;
      setBatches([...batches.current, targets]);
      const mustStart = !(runRef.current?.has_manager ?? false);
      setStartingManager(mustStart);
      if (mustStart) showToast("Manager not running — starting it before sending…");
      try {
        const res = await sendReviewComments(runId, toSendInputs(targets));
        // Reopened meanwhile or hidden, with a text not saved yet: the sent card is about to take its place.
        takeTyped(targets.map((d) => d.key));
        const left = changeDrafts((d) => dropSent(d, targets));
        for (const t of targets) if (!left.some((d) => d.key === t.key)) closeBox(t.key);
        await refreshRun();
        showToast(
          `${plural(res.sent.length, "comment")} sent as one message${res.manager_started ? " — manager started" : ""}. Open the Manager tab to see it; replies show up inline.`,
        );
      } catch (e: unknown) {
        // Nothing is lost: the drafts stay drafts, the operator retries.
        if (errorAlreadyShown(e)) showToast("Your drafts are kept.");
        else showToast(`Send failed — ${e instanceof Error ? e.message : String(e)}. Your drafts are kept.`, true);
      } finally {
        setBatches(batches.current.filter((b) => b !== targets));
        setStartingManager(false);
      }
    },
    [runId, runRef, sendDisabledReason, sendRefused, showToast, takeTyped, memory, closeBox, changeDrafts, setBatches, refreshRun, setStartingManager],
  );

  // CORE-239: « Send again » hands every comment the manager left unanswered to a new one.
  const lostIds = useMemo(() => lostCommentIds(reviewComments, managerRunning), [reviewComments, managerRunning]);
  const [resending, setResending] = useState(false);
  const resend = useCallback(async () => {
    const why = sendDisabledReason ?? sendRefused;
    if (why) {
      showToast(why, true);
      return;
    }
    if (lostIds.length === 0 || resending) return;
    setResending(true);
    try {
      const res = await resendReviewComments(runId, lostIds);
      await refreshRun();
      showToast(
        `${plural(res.resent.length, "comment")} sent again${res.manager_started ? " — manager started" : ""}. Replies show up inline.`,
      );
    } catch (e: unknown) {
      if (!errorAlreadyShown(e)) showToast(`Send again failed — ${e instanceof Error ? e.message : String(e)}`, true);
    } finally {
      setResending(false);
    }
  }, [lostIds, resending, runId, sendDisabledReason, sendRefused, showToast, refreshRun]);
  const delivery = useMemo(
    () => ({
      managerRunning,
      runHref: `/#/runs/${encodeURIComponent(runId)}`,
      onResend: () => void resend(),
      resending,
      resendCount: lostIds.length,
      resendRefused: sendDisabledReason ?? sendRefused ?? undefined,
    }),
    [managerRunning, runId, resend, resending, lostIds.length, sendDisabledReason, sendRefused],
  );

  const { editingKey, sendingKeys, startingManager, showResolved, showOutdated } = state;
  const commentsApi = useMemo<ReviewCommentsApi>(
    () => ({
      editingKey,
      sendingKeys,
      startingManager,
      pairLabel,
      sendDisabledReason,
      sendRefused,
      newBoxes,
      memory,
      openNew,
      closeBox,
      saveNew: (box, text) => {
        changeDrafts((d) => addDraft(d, box.anchor, box.scope, text));
        closeBox(box.id);
        showToast("Draft saved — kept in this browser until you send it.");
      },
      sendNew: (box, text) => {
        const next = changeDrafts((d) => addDraft(d, box.anchor, box.scope, text));
        closeBox(box.id);
        void send([next[next.length - 1].key]);
      },
      editDraft: openDraft,
      updateDraft: (key, text) => {
        changeDrafts((d) => updateDraft(d, key, text));
        closeBox(key);
      },
      deleteDraft: (key) => {
        changeDrafts((d) => removeDrafts(d, [key]));
        closeBox(key);
        showToast("Draft deleted.");
      },
      sendDraft: (key) => void send([key]),
      folded: (c, outdated) => isFolded(folds.get(c.id), c, outdated),
      toggleFold,
      sentLineClicked: () =>
        showToast("This line already has a sent comment. The agent's replies show up under it; add a new comment on another line.", true),
      resolve: (c) => void decide(c, "resolve"),
      reopen: (c) => void decide(c, "reopen"),
      resolveRefused: (c) => resolveOf?.(c.id),
      reopenRefused: (c) => reopenOf?.(c.id),
      deciding,
      unreadOf: (c) => unreadReplies(c, seen),
      flashing,
      markSeen,
      showResolved,
      showOutdated,
      writtenOnLabel,
      delivery,
    }),
    [
      editingKey,
      sendingKeys,
      startingManager,
      pairLabel,
      sendDisabledReason,
      sendRefused,
      resolveOf,
      reopenOf,
      changeDrafts,
      newBoxes,
      memory,
      openNew,
      openDraft,
      closeBox,
      folds,
      toggleFold,
      showToast,
      send,
      decide,
      deciding,
      seen,
      flashing,
      markSeen,
      showResolved,
      showOutdated,
      writtenOnLabel,
      delivery,
    ],
  );

  return { jumpComment, jumpUnread, send, commentsApi };
}
