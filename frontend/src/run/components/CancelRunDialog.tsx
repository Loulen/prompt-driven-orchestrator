import type { NodeProgress } from "../../shared/generated/NodeProgress";
import type { RunStatus } from "../../shared/generated/RunStatus";
import { ConfirmDialog } from "../../shared/ui/kit";
import { toast } from "../../shared/ui/toast";
import { cancelRun } from "../api/commands";
import { cancelRunText } from "../model/cancelRun";

/**
 * « Cancel this run? »: names the agents that stop and says what stays. Opened
 * from the Runs list, and from a Run that waits for a loop.
 */
export default function CancelRunDialog({
  runId,
  status,
  nodes,
  onClose,
}: {
  runId: string;
  status: RunStatus;
  /** The Run's working nodes. */
  nodes: readonly NodeProgress[];
  onClose: () => void;
}) {
  const { stops, keeps } = cancelRunText(status, nodes);
  return (
    <ConfirmDialog
      data-testid="cancel-run-dialog"
      confirmTestId="cancel-run-confirm"
      cancelTestId="cancel-run-keep"
      title="Cancel this run?"
      consequence={stops}
      actionLabel="Cancel run"
      cancelLabel="Keep it running"
      pendingLabel="Cancelling…"
      failedTitle="Cancelling failed"
      danger
      onConfirm={async () => {
        await cancelRun(runId);
        toast("Run cancelled", "success");
      }}
      onClose={onClose}
    >
      <p className="d-confirm__line" data-testid="cancel-run-keeps">
        {keeps}
      </p>
    </ConfirmDialog>
  );
}
