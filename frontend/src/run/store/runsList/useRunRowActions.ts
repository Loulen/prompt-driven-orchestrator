import { useRef, useState } from "react";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { forgetRun } from "../../api/runs";
import { pauseRun, renameRun, resumeRun, retryAll } from "../../api/commands";
import { useRunShell } from "../../../session/store/useRunShell";
import { toastRefusal } from "../../../shared/authorization/refusal";
import { announceArchivedRunsChanged } from "./useArchivedRuns";
import { archiveRun } from "./archivingRuns";
import { workNotRetainedOf, type RunLoss } from "../../model/retainedWork";

/**
 * The per-row actions of the Runs list: the confirm-gated cleanup / forget /
 * retry-all / cancel, pause / resume, the inline rename and the ad-hoc run shell.
 */
export function useRunRowActions(onSelectRun: (runId: string) => void) {
  const [confirmCleanup, setConfirmCleanup] = useState<
    { runId: string; status: RunStatus; refused?: RunLoss[] } | null
  >(null);
  const [confirmForget, setConfirmForget] = useState<string | null>(null);
  // #110 — run id awaiting Retry-all confirmation (the one destructive control).
  const [confirmRetryAll, setConfirmRetryAll] = useState<string | null>(null);
  // The Run whose « Cancel run » waits for its confirmation.
  const [confirmCancel, setConfirmCancel] = useState<string | null>(null);
  // Ad-hoc bash shell opened on a terminal run (#316). Holds the tmux session
  // name to attach the inline terminal to.
  const runShell = useRunShell();
  const [renamingRunId, setRenamingRunId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const renameInputRef = useRef<HTMLInputElement>(null);

  // CORE-378: the archive does not block. Its confirmation closes as it is
  // sent; the row waits until the daemon's events move it to Archived, the
  // status bar counts it, and a failure is toasted, the row given back.
  // Refused for a work not retained (the state changed since the dialog's
  // dry run), the dialog reopens on what would be lost; `force` archives
  // anyway.
  function handleCleanup(runId: string, status: RunStatus, force = false): Promise<void> {
    return archiveRun(runId, { force }).catch((error: unknown) => {
      const refused = force ? null : workNotRetainedOf(error);
      if (refused === null) throw error;
      setConfirmCleanup({ runId, status, refused });
    });
  }

  // The forget runs under its confirmation, which waits for it: it closes on
  // success and keeps a failure on screen, the daemon's message in its banner.
  // A forgotten Run is an archived one: the section Archived, which the
  // daemon pages apart (CORE-377), reads its pages again.
  async function handleForget(runId: string): Promise<void> {
    await forgetRun(runId);
    announceArchivedRunsChanged();
  }

  // #110 — Pause/Resume are cheap, reversible, fire-and-forget (a refusal is
  // said in a toast); the daemon's WS events re-drive the list state.
  async function handlePause(runId: string) {
    try {
      await pauseRun(runId);
    } catch (e) {
      // event-driven refresh will pick up state change; a refusal is said
      toastRefusal(e);
    }
  }

  async function handleResume(runId: string) {
    try {
      await resumeRun(runId);
    } catch (e) {
      // event-driven refresh will pick up state change; a refusal is said
      toastRefusal(e);
    }
  }

  // #110 — Retry-all is destructive (archives the original), so it's confirm-gated.
  // The daemon replies 201 with the offspring run_id; selecting it fires an
  // independent fetch-by-id (App's handleSelectRun) — safe before the WS refresh
  // lands the new row in `runs`.
  // It runs under its confirmation, which closes on success and says a failure.
  async function handleRetryAll(runId: string): Promise<void> {
    const { run_id } = await retryAll(runId);
    onSelectRun(run_id);
  }

  function startRename(run: RunListEntry) {
    setRenamingRunId(run.run_id);
    setRenameValue(run.name ?? "");
    setTimeout(() => renameInputRef.current?.focus(), 0);
  }

  async function commitRename() {
    if (!renamingRunId) return;
    // The input leaves at once: another Rename started before the daemon
    // answers must not be closed by this one's end.
    cancelRename();
    try {
      await renameRun(renamingRunId, renameValue.trim());
    } catch (e) {
      // event-driven refresh will pick up state change; a refusal is said
      toastRefusal(e);
    }
  }

  function cancelRename() {
    setRenamingRunId(null);
    setRenameValue("");
  }

  return {
    confirmCleanup,
    setConfirmCleanup,
    confirmForget,
    setConfirmForget,
    confirmRetryAll,
    setConfirmRetryAll,
    confirmCancel,
    setConfirmCancel,
    runShell,
    renamingRunId,
    renameValue,
    setRenameValue,
    renameInputRef,
    handleCleanup,
    handleForget,
    handlePause,
    handleResume,
    handleRetryAll,
    startRename,
    commitRename,
    cancelRename,
  };
}
