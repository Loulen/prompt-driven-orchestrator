/**
 * Why a Run waits for a bounded loop: it used all its laps, or it was closed by
 * hand, and its last lap leads to none of its exits. Names the loop (a link to
 * its panel), what the last lap ended on, the exits not followed (links to
 * their edge) and what a person can do; the park's own diagnostic is behind
 * « Details ». `onShowSelection`: the panel showing the banner gives way.
 */
import { Fragment } from "react";
import { Repeat } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { Banner } from "../../shared/ui/kit";
import type { LoopDecision, LoopExit } from "../model/loopDecision";
import { useEditStore } from "../store/editStore";
import LoopDecisionButtons from "./LoopDecisionButtons";

/** What stands before the exit `i` of `n` in « Ship, Docs and Ask a person ». */
function joint(i: number, n: number): string {
  if (i === 0) return "";
  return i === n - 1 ? " and " : ", ";
}

export function LoopOutOfLapsBanner({
  run,
  loop,
  onShowSelection,
}: {
  run: RunState;
  loop: LoopDecision;
  onShowSelection?: () => void;
}) {
  const setSelection = useEditStore((s) => s.setSelection);
  const show = (selection: Parameters<typeof setSelection>[0]) => {
    setSelection(selection);
    onShowSelection?.();
  };
  const exitLink = (exit: LoopExit) => (
    <button
      type="button"
      className="ei-budget__region"
      onClick={() => show({ kind: "edge", id: null, edgeIndex: exit.edgeIndex })}
      data-testid="run-loop-exit"
    >
      {exit.name}
    </button>
  );
  const { exits, verdict } = loop;
  const said = verdict !== null && (
    <>
      The last review says <code className="d-code">{verdict}</code>
    </>
  );
  const notFollowed = exits.length > 0 && (
    <>
      its {exits.length === 1 ? "exit" : "exits"} to{" "}
      {exits.map((exit, i) => (
        <Fragment key={exit.target}>
          {joint(i, exits.length)}
          {exitLink(exit)}
        </Fragment>
      ))}{" "}
      {exits.length === 1 ? "was" : "were"} not followed.
    </>
  );
  return (
    <div data-testid="run-out-of-laps">
      <Banner tone="awaiting" icon={Repeat} title={`${loop.closed ? "Loop closed" : "Loop out of laps"} · awaiting you`} />
      <p className="ei-budget" data-testid="run-out-of-laps-reason">
        Loop{" "}
        <button
          type="button"
          className="ei-budget__region"
          onClick={() => show({ kind: "region", id: null, regionId: loop.regionId })}
          data-testid="run-loop-region"
        >
          {loop.name}
        </button>{" "}
        {loop.closed ? "was closed by hand." : `used its ${loop.lap} ${loop.lap === 1 ? "lap" : "laps"}.`}{" "}
        {said ? (
          <>
            {said}
            {notFollowed ? <>, so {notFollowed}</> : ", and no exit leads out of the loop."}
          </>
        ) : notFollowed ? (
          <>It asked for one more lap, so {notFollowed}</>
        ) : (
          "No exit leads out of the loop."
        )}
      </p>
      <div className="ei-decision">
        <LoopDecisionButtons run={run} loop={loop} />
      </div>
      {run.awaiting_reason && (
        <details className="ei-decision__details">
          <summary data-testid="run-out-of-laps-details">Details</summary>
          <pre data-testid="run-awaiting-reason-text">{run.awaiting_reason}</pre>
        </details>
      )}
    </div>
  );
}
