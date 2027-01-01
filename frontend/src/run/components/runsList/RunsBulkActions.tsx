import { useMemo } from "react";
import { Archive, Pause, RotateCcw } from "lucide-react";
import { useExtensionBulkActions } from "../../../shared/extensions/useActions";
import { pauseRun, retryAll } from "../../api/commands";
import BulkActionBar, { type BulkAction } from "../../../pipeline/components/BulkActionBar";
import BulkActionModal from "../../../pipeline/components/BulkActionModal";
import { batchLabel } from "../../store/runsList/archivingRuns";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";

const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

/** The Runs tab's bulk-action bar and the confirm / progress modal of Retry
 *  and Pause. « Archive » opens none (CORE-774): its button counts the batch,
 *  and keeps the bar until the end once nothing is ticked any more. After the core's actions, the extensions' `runs/bulk` ones (#30), called
 *  with the selected Runs. */
export default function RunsBulkActions({ pane }: { pane: RunsPaneState }) {
  const {
    runSelIds, liveSelected, selectionArchive, archiveBatch, archiveSelection, retryItems, pauseItems,
    setRunBulkKind, clearSel, runBulkKind, handleRunsSettled, bulkRefused,
  } = pane;
  const extra = useMemo(() => ({ selection: { kind: "run" as const, ids: runSelIds } }), [runSelIds]);
  const extensionActions = useExtensionBulkActions("runs/bulk", extra);
  const taken = selectionArchive.count;
  const archive: BulkAction = {
    key: "archive",
    icon: <Archive size={14} strokeWidth={1.5} aria-hidden />,
    // A click made with Enter or Space has no pointer: its detail is 0.
    onClick: (e) => archiveSelection(e.detail === 0),
    ...(archiveBatch
      ? { label: batchLabel(archiveBatch), progress: archiveBatch }
      : selectionArchive.nothing
        ? { label: "Archive", kbd: "Del", disabledReason: selectionArchive.nothing }
        : { label: `Archive ${plural(taken, "run")}`, kbd: "Del", count: taken, description: selectionArchive.note }),
  };
  return (
    <>
      {/* #577 — the floating bulk bar of the Runs tab. */}
      {(runSelIds.length > 0 || archiveBatch) && (
        <BulkActionBar
          count={runSelIds.length}
          live={liveSelected > 0 ? { count: liveSelected, note: plural(liveSelected, "live run") } : null}
          actions={[
            // CORE-205: an action no selected Run allows the caller is greyed, with why.
            archive,
            {
              key: "retry" as const,
              label: "Retry",
              icon: <RotateCcw size={14} strokeWidth={1.5} aria-hidden />,
              disabled: retryItems.length === 0,
              disabledReason: bulkRefused.retry,
              onClick: () => setRunBulkKind("retry"),
            },
            {
              key: "pause" as const,
              label: "Pause",
              icon: <Pause size={14} strokeWidth={1.5} aria-hidden />,
              disabled: pauseItems.length === 0,
              disabledReason: bulkRefused.pause,
              onClick: () => setRunBulkKind("pause"),
            },
            ...extensionActions,
          ]}
          onClear={() => clearSel("runs")}
        />
      )}
      {runBulkKind === "retry" && (
        <BulkActionModal
          destructive
          runningLabel="Retrying"
          title={`Retry ${retryItems.length} run${retryItems.length === 1 ? "" : "s"}?`}
          description="This archives each selected run and starts a fresh run of the same pipeline. The archived runs stay viewable (read-only)."
          confirmLabel="Retry all"
          items={retryItems}
          run={(id) => retryAll(id).then(() => {})}
          onClose={() => setRunBulkKind(null)}
          onSettled={handleRunsSettled}
        />
      )}
      {runBulkKind === "pause" && (
        <BulkActionModal
          skipConfirm
          runningLabel="Pausing"
          title=""
          description=""
          confirmLabel="Pause"
          items={pauseItems}
          run={(id) => pauseRun(id)}
          onClose={() => setRunBulkKind(null)}
          onSettled={handleRunsSettled}
        />
      )}
    </>
  );
}
