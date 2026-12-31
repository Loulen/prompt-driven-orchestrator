import { useMemo } from "react";
import { Archive, LoaderCircle, Pause, RotateCcw, Trash2 } from "lucide-react";
import { useExtensionBulkActions } from "../../../shared/extensions/useActions";
import { cleanupRun, pauseRun, retryAll } from "../../api/commands";
import BulkActionBar from "../../../pipeline/components/BulkActionBar";
import BulkActionModal from "../../../pipeline/components/BulkActionModal";
import { cleanupTitle } from "./runsListTables";
import { archiveRefusal } from "./archiveRefusal";
import { useCountShown, useProposal } from "../../../proto771/mode";
import { archive, useArchive, useBatch } from "../../../proto771/archive";
import { fake, useFake } from "../../../proto771/fakeDaemon";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";

/** The Runs tab's bulk-action bar and the confirm / progress modal it opens.
 *  After the core's actions, the extensions' `runs/bulk` ones (#30), called
 *  with the selected Runs. */
export default function RunsBulkActions({ pane }: { pane: RunsPaneState }) {
  const {
    runSelIds, runningWillStop, cleanupItems, retryItems, pauseItems, setRunBulkKind, clearSel,
    runBulkKind, cleanupCascade, handleRunsSettled, bulkRefused, runById,
  } = pane;
  const extra = useMemo(() => ({ selection: { kind: "run" as const, ids: runSelIds } }), [runSelIds]);
  const extensionActions = useExtensionBulkActions("runs/bulk", extra);
  const proposal = useProposal();
  const withCount = useCountShown();
  const batch = useBatch("selection");
  const review = useArchive((s) => s.review);
  const { archiveSet, archiveSelection } = pane;
  const left = [
    ...(archiveSet.live > 0 ? [`${archiveSet.live} live run${archiveSet.live === 1 ? "" : "s"}`] : []),
    ...(archiveSet.liveParents > 0 ? [`${archiveSet.liveParents} with a running child`] : []),
  ].join(" and ");
  const archiveAction = batch
    ? {
        key: "archive", label: `Archiving ${batch.done} of ${batch.total} runs`, icon: <LoaderCircle size={14} strokeWidth={1.5} className="d-spin" aria-hidden />,
        text: `${batch.done}/${batch.total}`, onClick: () => {},
      }
    : {
        key: "archive", label: archiveSet.total === 0 ? "Archive" : `Archive ${archiveSet.total} run${archiveSet.total === 1 ? "" : "s"}`, kbd: "Del",
        icon: <Archive size={14} strokeWidth={1.5} aria-hidden />, text: withCount && archiveSet.total > 0 ? String(archiveSet.total) : undefined,
        description: [archiveSet.children > 0 ? `Includes ${archiveSet.children} child run${archiveSet.children === 1 ? "" : "s"}` : "", left ? `Leaves ${left}` : ""].filter(Boolean).join(". ") || undefined,
        disabled: archiveSet.total === 0,
        disabledReason: archiveSet.total === 0 ? (bulkRefused.cleanup ?? (left ? `Nothing to archive: ${left}` : "Already archived")) : undefined,
        onClick: archiveSelection,
      };
  if (proposal) {
    return (
      <>
        {(runSelIds.length > 0 || batch) && (
          <BulkActionBar
            count={runSelIds.length}
            live={archiveSet.live > 0 ? { count: archiveSet.live, note: `${archiveSet.live} live` } : null}
            actions={[
              archiveAction,
              ...(runSelIds.length === 0 ? [] : [
                { key: "retry", label: "Retry", icon: <RotateCcw size={14} strokeWidth={1.5} aria-hidden />, disabled: retryItems.length === 0, onClick: () => setRunBulkKind("retry") },
                { key: "pause", label: "Pause", icon: <Pause size={14} strokeWidth={1.5} aria-hidden />, disabled: pauseItems.length === 0, onClick: () => setRunBulkKind("pause") },
              ]),
            ]}
            onClear={() => clearSel("runs")}
          />
        )}
        {review && (
          <BulkActionModal
            title={review.length === 1 ? "Archive this run and lose its work?" : `Archive ${review.length} runs and lose their work?`}
            description="" confirmLabel="" runningLabel="Archiving" items={[]} run={() => Promise.resolve()}
            refusedOutcome={review}
            onOverride={() => {
              const roots = review.map((r) => ({ run_id: r.id, name: r.label }));
              useArchive.setState({ review: null });
              void archive(useFake.getState().runs, roots, `forced:${roots[0].run_id}`, true);
            }}
            refusal={archiveRefusal((id) => runById.get(id)?.name, () => Promise.resolve())}
            onClose={() => useArchive.setState({ review: null })}
            onSettled={() => {}}
          />
        )}
      </>
    );
  }
  return (
    <>
      {/* #577 — the floating bulk bar of the Runs tab. */}
      {runSelIds.length > 0 && (
        <BulkActionBar
          count={runSelIds.length}
          live={runningWillStop > 0 ? { count: runningWillStop, note: `${runningWillStop} running will stop` } : null}
          actions={[
            // CORE-205: an action no selected Run allows the caller is greyed, with why.
            {
              key: "cleanup" as const,
              label: "Cleanup",
              icon: <Trash2 size={14} strokeWidth={1.5} aria-hidden />,
              destructive: true,
              disabled: cleanupItems.length === 0,
              disabledReason: bulkRefused.cleanup,
              onClick: () => setRunBulkKind("cleanup"),
            },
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
      {runBulkKind === "cleanup" && (
        <BulkActionModal
          destructive
          runningLabel="Cleaning up"
          title={cleanupTitle(cleanupItems.length, cleanupCascade.finished)}
          description={
            <>
              This removes the selected runs' worktrees from disk and archives them.
              {runningWillStop > 0
                ? ` ${runningWillStop} running run${runningWillStop === 1 ? "" : "s"} will be stopped first.`
                : ""}
              {cleanupCascade.live > 0
                ? ` ${cleanupCascade.live} child run${cleanupCascade.live === 1 ? " is" : "s are"} still live: the daemon will refuse to archive ${cleanupCascade.live === 1 ? "its" : "their"} parent until ${cleanupCascade.live === 1 ? "it is" : "they are"} stopped.`
                : ""}{" "}
              Completed outputs are kept — each run stays viewable (read-only). This can't be
              undone.
            </>
          }
          confirmLabel="Cleanup"
          items={cleanupItems}
          run={(id) => ((fake.hint = cleanupItems.length), cleanupRun(id))}
          refusal={archiveRefusal(
            (id) => runById.get(id)?.name,
            (id) => cleanupRun(id, { force: true }),
          )}
          onClose={() => setRunBulkKind(null)}
          onSettled={handleRunsSettled}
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
