import { useMemo } from "react";
import { Archive, Copy, Pause, Pencil, Play, RotateCcw, SquareTerminal, Trash2 } from "lucide-react";
import { isLiveRun, isTerminalRun } from "../../model/runStatus";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { ExtensionMenuGroups } from "../../../shared/extensions/ExtensionActions";
import type { RunEntity } from "../../../shared/extensions/contract";
import { DropdownMenuSeparator } from "../../../shared/ui/dropdown-menu";
import RowMenu, { ROW_MENU_EXTENSION_ITEM, RowMenuItem } from "../../../shared/ui/RowMenu";
import { reasonsOf } from "../../../shared/ui/menuReasons";
import { toast } from "../../../shared/ui/toast";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";
import { copyToClipboard } from "../../../shared/lib/clipboard";

/** What the menu reads of the Runs tab's state. */
export type RunRowMenuPane = Pick<
  RunsPaneState,
  | "startRename"
  | "handlePause"
  | "handleResume"
  | "setConfirmRetryAll"
  | "handleArchive"
  | "setConfirmCleanup"
  | "setConfirmForget"
  | "runShell"
>;

/** Why the caller may not make each gesture of a row (CORE-205), absent when allowed. */
export interface RunRowRefusals {
  cleanup?: string;
  rename?: string;
  forget?: string;
  pause?: string;
  resume?: string;
  retryAll?: string;
}

/**
 * The row's « ⋯ » menu (#30): the row's verbs (those of its hover icons, plus
 * Copy run id), the extensions' `run/item/menu` groups, then the destructive
 * entry. Its context hands the row's Run over as `entity`. A verb the caller
 * may not make stays, greyed; the menu says why at its foot (CORE-205).
 */
export default function RunRowMenu({
  run,
  pane,
  isRenaming,
  canPause,
  canResume,
  canRetryAll,
  canCleanup,
  archiving,
  archiveRefused,
  canForget,
  refused,
}: {
  run: RunListEntry;
  pane: RunRowMenuPane;
  isRenaming: boolean;
  canPause: boolean;
  canResume: boolean;
  canRetryAll: boolean;
  canCleanup: boolean;
  /** Its archive is under way: the entry does nothing more. */
  archiving: boolean;
  /** Why it cannot be archived (a finished Run's live child, the caller's right), or `undefined`. */
  archiveRefused?: string;
  /** An archived Run: Forget applies. */
  canForget: boolean;
  /** CORE-42, CORE-205: the gestures the caller may not make, and why. */
  refused: RunRowRefusals;
}) {
  const {
    startRename, handlePause, handleResume, setConfirmRetryAll, handleArchive, setConfirmCleanup, setConfirmForget, runShell,
  } = pane;
  const live = isLiveRun(run.status);
  const isArchived = run.status === "archived";
  const archiveFromMenu = (byKeyboard: boolean) => {
    void handleArchive(run.run_id, { byKeyboard });
    // The menu gives the focus back to its button, which leaves for the spinner: a keyboard user keeps their place on the row.
    if (byKeyboard) setTimeout(() => focusRow(run.run_id), 0);
  };
  const label = run.name || run.run_id;
  const extra = useMemo(() => ({ entity: runEntity(run) }), [run]);
  const reasons = reasonsOf(
    !isRenaming && refused.rename,
    canPause && refused.pause,
    canResume && refused.resume,
    canRetryAll && refused.retryAll,
    canCleanup && archiveRefused,
    canForget && refused.forget,
  );
  return (
    <RowMenu label={`More actions for ${label}`} testId="run-row-menu" reasons={reasons}>
      {!isRenaming && (
        <RowMenuItem data-testid="run-menu-rename" disabledReason={refused.rename} onClick={() => startRename(run)}>
          <Pencil /> Rename
        </RowMenuItem>
      )}
      {canPause && (
        <RowMenuItem data-testid="run-menu-pause" disabledReason={refused.pause} onClick={() => handlePause(run.run_id)}>
          <Pause /> Pause
        </RowMenuItem>
      )}
      {canResume && (
        <RowMenuItem data-testid="run-menu-resume" disabledReason={refused.resume} onClick={() => handleResume(run.run_id)}>
          <Play /> Resume
        </RowMenuItem>
      )}
      {canRetryAll && (
        <RowMenuItem
          data-testid="run-menu-retry-all"
          disabledReason={refused.retryAll}
          onClick={() => setConfirmRetryAll(run.run_id)}
        >
          <RotateCcw /> Retry all
        </RowMenuItem>
      )}
      {isTerminalRun(run.status) && !isArchived && (
        <RowMenuItem data-testid="run-menu-open-shell" onClick={() => void runShell.open(run.run_id, run.name)}>
          <SquareTerminal /> Open shell
        </RowMenuItem>
      )}
      <RowMenuItem data-testid="run-menu-copy-id" onClick={() => copyRunId(run.run_id)}>
        <Copy /> Copy run id
      </RowMenuItem>
      <ExtensionMenuGroups location="run/item/menu" extra={extra} itemClassName={ROW_MENU_EXTENSION_ITEM} />
      {(canCleanup || canForget) && <DropdownMenuSeparator />}
      {canCleanup && (
        <RowMenuItem
          // Nothing is lost of a finished Run: only what stops a live one is red.
          variant={live ? "destructive" : "default"}
          data-testid="run-menu-cleanup"
          data-run-id={run.run_id}
          disabled={archiving}
          disabledReason={archiveRefused}
          onClick={(e) => {
            if (live) setConfirmCleanup(run.run_id);
            else archiveFromMenu(e.detail === 0);
          }}
        >
          <Archive /> {live ? "Stop and archive" : "Archive"}
        </RowMenuItem>
      )}
      {canForget && (
        <RowMenuItem
          variant="destructive"
          data-testid="run-menu-forget"
          disabledReason={refused.forget}
          onClick={() => setConfirmForget(run.run_id)}
        >
          <Trash2 /> Forget
        </RowMenuItem>
      )}
    </RowMenu>
  );
}

function focusRow(runId: string) {
  document.querySelector<HTMLElement>(`aside [data-run-row="${CSS.escape(runId)}"]`)?.focus({ preventScroll: true });
}

/** A row's Run, as its menu's context hands it over. */
function runEntity(run: RunListEntry): RunEntity {
  return {
    kind: "run",
    id: run.run_id,
    name: run.name ?? null,
    pipeline: run.pipeline_name,
    status: run.status,
    attributes: run.attributes ?? {},
  };
}

function copyRunId(runId: string) {
  void copyToClipboard(runId).then((ok) =>
    ok ? toast("Run id copied") : toast("The clipboard is not available", "error"),
  );
}
