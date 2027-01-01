import { LoaderCircle, Square } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { Banner, Button, usePending } from "../../shared/ui/kit";
import { cancelRun } from "../api/commands";
import { isPreparing, preparationLine, preparationText, preparationTitle } from "../model/runPreparation";
import { useWhyNotOnRun } from "../store/gestureRightsStore";

/**
 * The Bandeau de préparation (CORE-442): a Run en préparation, its Runner
 * getting its workspace, nothing started yet. Where the waiting Run's banner
 * stands, neutral like it (nobody has to act): its Runner and its phase, a
 * bar (indeterminate: the Runner does not say how far), Stop, and that the
 * page may be left. Gone, without a reload, once the first node starts.
 */
export default function PreparationBanner({ run, onStopped }: { run: RunState | null; onStopped?: () => void }) {
  const whyNot = useWhyNotOnRun(run?.run_id);
  const stop = usePending();
  if (!run || !isPreparing(run.status)) return null;
  const onStop = () =>
    void stop
      .run(async () => {
        await cancelRun(run.run_id);
        onStopped?.();
      })
      // The request names its own failure (« Stopping run »).
      .catch(() => {});
  return (
    <div data-testid="run-preparing">
      <Banner
        tone="skipped"
        icon={LoaderCircle}
        wrap
        title={preparationTitle(run.preparation, run.target_repo)}
        text={preparationText(run.preparation)}
        progress="indeterminate"
        progressLabel={preparationLine(run.preparation)}
        actions={
          <Button
            size="sm"
            icon={Square}
            onClick={onStop}
            pending={stop.pending && "Stopping…"}
            disabledReason={whyNot("cancel_run")}
            title="Ends the Run without starting anything"
            data-testid="run-preparing-stop"
          >
            Stop
          </Button>
        }
      />
    </div>
  );
}

/** The same preparation, as a line above the Run's canvas. */
export function PreparationLine({ run }: { run: RunState | null }) {
  if (!run || !isPreparing(run.status)) return null;
  return (
    <div className="cv-line" data-st="skipped" data-testid="run-preparing-line" role="status" title={preparationText(run.preparation)}>
      <LoaderCircle size={13} strokeWidth={1.5} aria-hidden />
      <span className="cv-line__msg">{preparationLine(run.preparation)}</span>
    </div>
  );
}
