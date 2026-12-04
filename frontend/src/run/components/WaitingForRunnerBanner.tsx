import { Hourglass, Square } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { Banner, Button, usePending } from "../../shared/ui/kit";
import { cancelRun } from "../api/commands";
import { WAITING_FOR_RUNNER_TEXT, waitingForRunnerTitle } from "../model/runStatus";
import { useWhyNotOnRun } from "../store/gestureRightsStore";

/**
 * A Run en attente (API 0.46): created, nothing started until a Runner that
 * can carry it has a free place. Neutral (nobody has to act), the hourglass
 * of a node waiting for a place; Stop ends it without starting anything, and
 * the Runs behind it move up.
 */
export default function WaitingForRunnerBanner({ run, onStopped }: { run: RunState | null; onStopped?: () => void }) {
  const whyNot = useWhyNotOnRun(run?.run_id);
  const stop = usePending();
  if (!run || run.status !== "waiting_for_runner") return null;
  const onStop = () =>
    void stop
      .run(async () => {
        await cancelRun(run.run_id);
        onStopped?.();
      })
      // The request names its own failure (« Stopping run »).
      .catch(() => {});
  return (
    <div data-testid="run-waiting-for-runner">
      <Banner
        tone="skipped"
        icon={Hourglass}
        wrap
        title={waitingForRunnerTitle(run.queue_rank)}
        text={WAITING_FOR_RUNNER_TEXT}
        actions={
          <Button
            size="sm"
            icon={Square}
            onClick={onStop}
            pending={stop.pending && "Stopping…"}
            disabledReason={whyNot("cancel_run")}
            title="Ends the Run without starting anything"
            data-testid="run-waiting-stop"
          >
            Stop
          </Button>
        }
      />
    </div>
  );
}

/** The same wait, as a line above the Run's canvas. */
export function WaitingForRunnerLine({ run }: { run: RunState | null }) {
  if (!run || run.status !== "waiting_for_runner") return null;
  return (
    <div className="cv-line" data-st="skipped" data-testid="run-waiting-for-runner-line" role="status" title={WAITING_FOR_RUNNER_TEXT}>
      <Hourglass size={13} strokeWidth={1.5} aria-hidden />
      <span className="cv-line__msg">{waitingForRunnerTitle(run.queue_rank)}</span>
    </div>
  );
}
