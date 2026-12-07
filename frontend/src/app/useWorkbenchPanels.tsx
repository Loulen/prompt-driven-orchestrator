import { useNarrowScreen, usePanelCollapse, usePanelHotkeys } from "../hooks/usePanelCollapse";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { PanelRail } from "../shared/ui/PanelRail";
import RunsRail from "./RunsRail";

/**
 * The side panels of the Mode Canvas the person collapses to a rail
 * (CORE-481): the Runs list (one state with the Mode Chat's) and the detail
 * panel on the right, by their header's button or `[` and `]`. Collapsing the
 * detail changes neither the Sélection nor the address: only the pane goes.
 * The right pane already collapses on its own when it has nothing to show
 * (`routerCollapsed`, #949): no rail then. On a phone-width screen nothing is
 * collapsed and the keys do nothing: the state waits for a wide screen.
 */
export function useWorkbenchPanels({
  routerCollapsed,
  keysOn,
  runs,
  detailLabel,
}: {
  routerCollapsed: boolean;
  /** The Workbench is in front (no Mode Chat, no surface over it). */
  keysOn: boolean;
  runs: readonly RunListEntry[];
  /** The rail's name of the detail panel: the node's, say. */
  detailLabel: string;
}) {
  const narrow = useNarrowScreen();
  const runsPanel = usePanelCollapse("runs");
  const detail = usePanelCollapse("detail");
  const runsCollapsed = runsPanel.collapsed && !narrow;
  const detailCollapsed = detail.collapsed && !narrow;
  const detailRail = detailCollapsed && !routerCollapsed;
  usePanelHotkeys(
    runsPanel.toggle,
    () => {
      if (!routerCollapsed) detail.toggle();
    },
    keysOn && !narrow,
  );
  return {
    leftCollapsed: runsCollapsed,
    rightCollapsed: routerCollapsed || detailCollapsed,
    collapseRuns: () => runsPanel.setCollapsed(true),
    leftRail: runsCollapsed ? <RunsRail runs={runs} /> : null,
    rightRail: detailRail ? (
      <PanelRail
        side="right"
        label={detailLabel}
        expandLabel="Expand the node panel"
        kbd="]"
        onExpand={() => detail.setCollapsed(false)}
        testId="detail-rail"
      />
    ) : null,
  };
}
