import { usePanelCollapse } from "../hooks/usePanelCollapse";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { RunStatus } from "../shared/generated/RunStatus";
import { StatusIcon } from "../shared/ui/kit";
import { PanelRail } from "../shared/ui/PanelRail";

/** The statuses the Runs rail keeps in sight, the most urgent first. */
const RAIL_STATUSES: { status: RunStatus; word: string }[] = [
  { status: "awaiting_user", word: "waiting for you" },
  { status: "running", word: "running" },
];

/**
 * The Runs list collapsed (CORE-481): its rail, with an icon per status that
 * needs an eye (waiting for you, running) and their count in its tooltip.
 * Both modes show it; a click reopens the list.
 */
export default function RunsRail({ runs }: { runs: readonly RunListEntry[] }) {
  const { setCollapsed } = usePanelCollapse("runs");
  return (
    <PanelRail
      side="left"
      label="Runs"
      expandLabel="Expand the Runs list"
      kbd="["
      onExpand={() => setCollapsed(false)}
      testId="runs-rail"
    >
      {RAIL_STATUSES.map(({ status, word }) => {
        const n = runs.filter((r) => r.status === status).length;
        return n > 0 ? (
          <span key={status} data-testid={`runs-rail-${status}`}>
            <StatusIcon kind="run" status={status} title={`${n} Run${n > 1 ? "s" : ""} ${word}`} />
          </span>
        ) : null;
      })}
    </PanelRail>
  );
}
