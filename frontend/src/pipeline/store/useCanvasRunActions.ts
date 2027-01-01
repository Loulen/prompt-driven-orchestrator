/**
 * The canvas toolbar's Run actions: the Review quick access, and on a finished Run reopen, retry-all and the shell.
 */

import { useCallback, useState } from "react";
import type { RunState } from "../../shared/generated/RunState";
import { isTerminalRun } from "../../run/model/runStatus";
import { pendingCount, pendingTone, reviewQuickAccessTitle } from "../../review/model/commentStatus";
import { reviewUrl, runHasDiff } from "../../run/model/runRefs";
import { useReviewSeen } from "../../review/store/useReviewUnread";
import { reopenRun, retryAll } from "../../run/api/commands";
import { useRunShell } from "../../session/store/useRunShell";
import { useShellRefusals } from "../../session/store/useShellRefusals";
import { useWhyNotOnRun } from "../../run/store/gestureRightsStore";
import { toastRefusal } from "../../shared/authorization/refusal";
// #723 — orchestrator pastilles on the run-view node card.

/** Why a Run stopped while it waited for a Runner cannot be reopened in place: Retry all asks for a Runner again. */
export const NEVER_HAD_A_RUNNER = "Stopped while it waited for a Runner: nothing of it ever started. Retry it whole instead.";

export function useCanvasRunActions(activeRunState: RunState | null, onSelectRun?: (runId: string) => void) {
  // #752 (CONTEXT.md « Accès rapide Review »): the toolbar's Review quick access
  // — a link to the Run's Review page with the pending-comment pill — on every
  // non-archived Run (an archived Run has no diff to review). The tone follows
  // the same "seen" marker as the Diff tab's unread pill. Repositories moved to
  // a tab of the Run panel, so the old sidebar toggle is gone.
  const reviewSeen = useReviewSeen(activeRunState ?? null);
  // CORE-383: nor on a Run without repository (no diff at all).
  const reviewHref =
    activeRunState != null && activeRunState.status !== "archived" && runHasDiff(activeRunState)
      ? reviewUrl(activeRunState.run_id)
      : undefined;
  const reviewPending = pendingCount(activeRunState?.review_comments);
  const reviewTone = pendingTone(activeRunState?.review_comments, reviewSeen);
  const reviewTitle = reviewQuickAccessTitle(activeRunState?.review_comments, reviewSeen);

  // #598 / ADR-0049: the finished-run action group is contextual to a TERMINAL,
  // non-archived run (`isTerminalRun` INCLUDES `archived`, so exclude it — an
  // archived run has no worktree to reopen or shell into). Absent on a live run.
  const finishedRun =
    activeRunState != null &&
    isTerminalRun(activeRunState.status) &&
    activeRunState.status !== "archived";

  // Ad-hoc bash shell opened on the terminal run from the toolbar (#316/#598).
  const runShell = useRunShell();
  // Retry-all confirm gate (destructive: archive + fresh run).
  const [confirmRetryAll, setConfirmRetryAll] = useState(false);

  const handleReopen = useCallback(async () => {
    if (!activeRunState) return;
    // Optimistic: the daemon re-projects to `running` and broadcasts events; the
    // App's SSE subscription refreshes the run state, so the group disappears on
    // its own. No modal (contrast with Retry-all) — one click, one round-trip.
    try {
      await reopenRun(activeRunState.run_id);
    } catch (e) {
      // The daemon gate may 409 (e.g. a live run raced terminal); nothing
      // actionable here — the run state refresh will reconcile the UI. A
      // refusal of the caller's rights is said (CORE-42).
      toastRefusal(e);
    }
  }, [activeRunState]);

  // Runs under its confirmation, which closes on success (its `onCancel`) and
  // keeps a refusal on screen.
  const handleRetryAll = useCallback(async () => {
    if (!activeRunState) return;
    const { run_id } = await retryAll(activeRunState.run_id);
    onSelectRun?.(run_id);
  }, [activeRunState, onSelectRun]);

  const { open: openShell } = runShell;
  const handleOpenShell = useCallback(async () => {
    if (activeRunState) await openShell(activeRunState.run_id, activeRunState.name);
  }, [activeRunState, openShell]);
  // ACD-717: the shell of a Run on the machine may be refused where a sandboxed one is not.
  const shellRun = finishedRun
    ? { project_id: activeRunState.project_id, sandboxed: activeRunState.sandbox !== "off" }
    : null;
  const whyNotOpenShell = useShellRefusals(shellRun ? [shellRun] : []);
  const openShellRefused = shellRun ? whyNotOpenShell(shellRun) : undefined;
  // CORE-42, CORE-205: Reopen and Retry all greyed, with why, when the caller may not make them.
  const whyNotOnRun = useWhyNotOnRun(activeRunState?.run_id);
  // API 0.46: a Run stopped while it waited for a Runner never had one; the daemon refuses its reopen.
  const reopenRefused = activeRunState?.never_had_a_runner ? NEVER_HAD_A_RUNNER : whyNotOnRun("reopen_run");
  const retryAllRefused = whyNotOnRun("retry_all");
  return { reviewHref, reviewPending, reviewTone, reviewTitle, finishedRun, runShell, confirmRetryAll, setConfirmRetryAll, handleReopen, handleRetryAll, handleOpenShell, reopenRefused, retryAllRefused, openShellRefused };
}
