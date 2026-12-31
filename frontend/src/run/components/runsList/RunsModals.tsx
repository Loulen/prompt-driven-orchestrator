import { isLiveRun } from "../../model/runStatus";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { cascadeImpact } from "../../model/runTree";
import CancelRunDialog from "../CancelRunDialog";
import CleanupConfirmModal from "../CleanupConfirmModal";
import ForgetRunModal from "../ForgetRunModal";
import RunShellModal from "../../../session/components/RunShellModal";
import RetryAllConfirmModal from "./RetryAllConfirmModal";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";

interface Props {
  pane: RunsPaneState;
  runs: RunListEntry[];
}

/**
 * The Runs tab's overlays: the per-row confirms and the run shell. Rendered at
 * the panel's root, whatever the active tab.
 */
export default function RunsModals({ pane, runs }: Props) {
  const {
    confirmCleanup, setConfirmCleanup, handleCleanup, confirmForget, setConfirmForget, handleForget,
    runShell, confirmRetryAll, setConfirmRetryAll,
    handleRetryAll, confirmCancel, setConfirmCancel,
  } = pane;
  // Gone from the list, or finished meanwhile: nothing left to cancel.
  const cancelled = runs.find((r) => r.run_id === confirmCancel && isLiveRun(r.status));
  return (
    <>
      {confirmCleanup && (
        <CleanupConfirmModal
          key={`${confirmCleanup.runId}-${confirmCleanup.refused ? "refused" : "check"}`}
          runId={confirmCleanup.runId}
          isLive={
            isLiveRun(confirmCleanup.status)
          }
          cascade={cascadeImpact(runs, [confirmCleanup.runId])}
          refused={confirmCleanup.refused}
          nameOf={(id) => runs.find((r) => r.run_id === id)?.name}
          onConfirm={(force) => handleCleanup(confirmCleanup.runId, confirmCleanup.status, force)}
          onCancel={() => setConfirmCleanup(null)}
        />
      )}

      {confirmForget && (
        <ForgetRunModal
          runId={confirmForget}
          onConfirm={() => handleForget(confirmForget)}
          onCancel={() => setConfirmForget(null)}
        />
      )}

      {runShell.shell && (
        <RunShellModal session={runShell.shell.session} runName={runShell.shell.runName} onClose={runShell.close} />
      )}

      {cancelled && (
        <CancelRunDialog
          runId={cancelled.run_id}
          status={cancelled.status}
          nodes={cancelled.nodes ?? []}
          onClose={() => setConfirmCancel(null)}
        />
      )}

      {confirmRetryAll && (
        <RetryAllConfirmModal
          onConfirm={() => handleRetryAll(confirmRetryAll)}
          onCancel={() => setConfirmRetryAll(null)}
        />
      )}
    </>
  );
}
