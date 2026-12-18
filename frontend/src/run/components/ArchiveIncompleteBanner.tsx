import { RotateCcw } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { Banner, Button } from "../../shared/ui/kit";
import { incompleteDetail, whatIsLeft } from "../model/archiveIncomplete";
import { useWhyNotOnRun } from "../store/gestureRightsStore";
import { retryArchiveCleanup, useRetryingTeardown } from "../store/runsList/retryingTeardowns";

/**
 * CORE-586: an archived Run whose teardown left folders on the disk (an
 * Archivage incomplet), first in its Info tab: what is left and its size, the
 * cause and the last attempt, and « Retry » (the archive's right, greyed with
 * the refusal's sentence otherwise). While it retries, « Retrying… » and a
 * bar; the daemon's event then removes the banner (a toast says what was
 * reclaimed) or updates it.
 */
export default function ArchiveIncompleteBanner({ run }: { run: RunState | null }) {
  const whyNot = useWhyNotOnRun(run?.run_id);
  const retrying = useRetryingTeardown(run?.run_id ?? "");
  const incomplete = run?.status === "archived" ? run.archive_incomplete : undefined;
  if (!run || !incomplete) return null;
  const onRetry = () =>
    // The request names its own failure (« Retrying archive cleanup »).
    void retryArchiveCleanup(run.run_id, incomplete.bytes_left).catch(() => {});
  return (
    <div data-testid="run-archive-incomplete">
      <Banner
        tone="failed"
        wrap
        title="Archive incomplete"
        text={whatIsLeft(incomplete)}
        detail={incompleteDetail(incomplete)}
        detailTestId="run-archive-incomplete-detail"
        progress={retrying ? "indeterminate" : undefined}
        progressLabel="Retrying archive cleanup"
        actions={
          <Button
            size="sm"
            icon={RotateCcw}
            onClick={onRetry}
            pending={retrying && "Retrying…"}
            disabledReason={whyNot("cleanup_run")}
            title="Removes again what the archive left on the disk"
            data-testid="run-archive-incomplete-retry"
          >
            Retry
          </Button>
        }
      />
    </div>
  );
}
