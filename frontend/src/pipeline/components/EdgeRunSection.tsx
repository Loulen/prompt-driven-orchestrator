import { useState } from "react";
import { ChevronDown, Hourglass, Split } from "lucide-react";
import type { EdgeBranches } from "../../shared/generated/EdgeBranches";
import type { LapBranch } from "../../shared/generated/LapBranch";
import { Button, Chip, EmptyState, KeyValue, Section } from "../../shared/ui/kit";
import { LAPS_SHOWN, outcomeText, readText, waitText } from "../../run/model/branches";

function LapAnswer({ lap }: { lap: LapBranch }) {
  const read = readText(lap);
  return (
    <span className="ei-lap" title={read ? `${outcomeText(lap)} · ${read}` : outcomeText(lap)}>
      <Chip tone={lap.outcome === "taken" ? "done" : "neutral"}>{outcomeText(lap)}</Chip>
      {read && <span className="d-mono ei-trunc">{read}</span>}
    </span>
  );
}

/**
 * What the Run did with this edge: one line per lap of its loop, the latest
 * first, or a single line. `branch`: the daemon's answer, `null` until it came.
 */
export function EdgeRunSection({ branch, nameOf }: { branch: EdgeBranches | null; nameOf: (id: string) => string }) {
  const [all, setAll] = useState(false);
  const laps = branch?.laps ?? [];
  const shown = all ? laps : laps.slice(0, LAPS_SHOWN);
  const earlier = laps.length - shown.length;
  const wait = branch && waitText(branch, nameOf);
  return (
    <Section title="In this run">
      <div data-testid="edge-run-section">
        {laps.length === 0 ? (
          <EmptyState icon={Split} layout="row">
            Not judged yet
          </EmptyState>
        ) : (
          <KeyValue
            rows={shown.map((lap, i) => ({
              k: lap.lap === null ? "Branch" : `Lap ${lap.lap}${i === 0 ? ", latest" : ""}`,
              v: <LapAnswer lap={lap} />,
              attrs: { "data-outcome": lap.outcome },
            }))}
          />
        )}
        {earlier > 0 && (
          <Button size="sm" tone="ghost" icon={ChevronDown} onClick={() => setAll(true)} data-testid="edge-run-earlier">
            {`Show ${earlier} earlier ${earlier === 1 ? "lap" : "laps"}`}
          </Button>
        )}
        {wait && (
          <p className="ei-wait" data-testid="edge-run-wait">
            <Hourglass size={14} strokeWidth={1.5} aria-hidden />
            <span>{wait}</span>
          </p>
        )}
      </div>
    </Section>
  );
}
