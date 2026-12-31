import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunState } from "../../shared/generated/RunState";
import { Section } from "../../shared/ui/kit";
import { takesLaps, type LoopDecision } from "../model/loopDecision";
import LoopDecisionButtons, { AddLapsButton } from "./LoopDecisionButtons";
import { RegionInfoNote } from "./RegionCostSection";

/**
 * The laps of a bounded loop on a live Run, « 2 of 5 », and « Add laps… » from
 * its first lap on; the three choices once the Run waits for the loop.
 */
export function RegionLapsSection({ run, loop }: { run: RunState; loop: LoopDecision }) {
  if (!takesLaps(run, loop)) return null;
  return (
    <Section title="Laps">
      <div className="ei-laps" data-testid="region-laps">
        <span className="ei-laps__count" data-testid="region-laps-count">
          <strong>{loop.lap}</strong>
          {loop.cap !== null && (
            <>
              {" "}
              of <strong>{loop.cap}</strong>
            </>
          )}
        </span>
        {loop.waiting ? <LoopDecisionButtons run={run} loop={loop} /> : <AddLapsButton run={run} loop={loop} />}
      </div>
    </Section>
  );
}

/** « Edit for this run »: the Run applies another number of laps than the one written here. */
export function AppliedLapsNote({ run, region }: { run: RunState; region: LoopRegion }) {
  const applied = run.region_max_iter_overrides?.[region.id];
  if (applied == null || applied === region.max_iter) return null;
  return (
    <RegionInfoNote
      testid="region-applied-laps"
      text={`The Run applies max ${applied}, set since it started. A number saved here replaces it.`}
    />
  );
}
