import { Hourglass, Server, Square } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { Banner, Button, usePending } from "../../shared/ui/kit";
import { cancelRun } from "../api/commands";
import { waitingForRunnerTitle, waitingText } from "../model/runStatus";
import { useWhyNotOnRun } from "../store/gestureRightsStore";

/** Follow the link of a wait: one of the interface here, an address in its own tab. */
function followWaitLink(link: string) {
  if (link.startsWith("#")) window.location.hash = link;
  else if (/^(\/|https?:\/\/)/.test(link)) window.open(link, "_blank", "noopener,noreferrer");
}

/**
 * A Run en attente (API 0.46): created, nothing started until a Runner that
 * can carry it has a free place. Neutral (nobody has to act), the hourglass
 * of a node waiting for a place; Stop ends it without starting anything, and
 * the Runs behind it move up. When the Runner provider says why it waits
 * (contract 1.9), its words replace the banner's, with a button toward its link.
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
  const link = run.waiting?.link;
  return (
    <div data-testid="run-waiting-for-runner">
      <Banner
        tone="skipped"
        icon={Hourglass}
        wrap
        title={waitingForRunnerTitle(run.queue_rank)}
        text={waitingText(run)}
        actions={
          <>
            {link && (
              <Button size="sm" icon={Server} onClick={() => followWaitLink(link)} data-testid="run-waiting-link">
                {run.waiting?.link_label || "Open"}
              </Button>
            )}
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
          </>
        }
      />
    </div>
  );
}

/** The same wait, as a line above the Run's canvas. */
export function WaitingForRunnerLine({ run }: { run: RunState | null }) {
  if (!run || run.status !== "waiting_for_runner") return null;
  return (
    <div className="cv-line" data-st="skipped" data-testid="run-waiting-for-runner-line" role="status" title={waitingText(run)}>
      <Hourglass size={13} strokeWidth={1.5} aria-hidden />
      <span className="cv-line__msg">{waitingForRunnerTitle(run.queue_rank)}</span>
    </div>
  );
}
