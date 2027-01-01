import LoopDecisionButtons from "../../../pipeline/components/LoopDecisionButtons";
import type { LoopDecision } from "../../../pipeline/model/loopDecision";
import type { RunState } from "../../../shared/generated/RunState";
import { StatusIcon } from "../../../shared/ui/kit";
import { runPathState } from "../../model/runPathState";
import { useEndedOn } from "../../store/runsList/archivedRunRows";

/**
 * What ends the Path when no node carries it on (CORE-757): « The Run reached
 * End », « The Run waits for you »… and, for a loop out of laps, the banner's
 * own three buttons.
 */
export default function PathRunState({ run, loop }: { run: RunState; loop: LoopDecision | null }) {
  const { status, text } = runPathState(run, useEndedOn(run.run_id, run.status));
  return (
    <section className="chat-path__end" aria-label="State of the Run" data-testid="chat-run-end">
      <p className="chat-path__sentence">
        <StatusIcon kind="run" status={status} />
        <span>{text}</span>
      </p>
      {loop && (
        <>
          <p className="chat-path__why">{loop.closed ? "Loop closed" : "Loop out of laps"}</p>
          <LoopDecisionButtons run={run} loop={loop} />
        </>
      )}
    </section>
  );
}
