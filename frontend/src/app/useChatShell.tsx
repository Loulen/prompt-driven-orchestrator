import type { ReactNode } from "react";
import { usePageMode } from "../hooks/usePageMode";
import type { RunState } from "../shared/generated/RunState";
import { useEditStore } from "../pipeline/store/editStore";
import { selectedRunOf, type Selection } from "./selection";
import { writeNodeAddress } from "./useSelectionAddress";
import { loopAwaitingDecision, loopDecision } from "../pipeline/model/loopDecision";
import { chatNodeOf } from "../run/model/chatNode";
import { chosenNode, useLandedNode } from "../run/store/landedNode";
import { lazyView } from "../shared/lib/lazyView";

const ChatModePage = lazyView(() => import("../run/components/chat/ChatModePage"));

/**
 * The Mode Chat in the shell (CONTEXT.md « Mode Chat », CORE-461): shown when
 * the device's mode is Chat and the Sélection is a Run (it presents that
 * Sélection, at its address; the home and the pipelines stay in the Mode
 * Canvas's shell). Gives the page to put in place of the canvas panes; the
 * switch between the modes is the Run's own (CORE-481), never the top bar's.
 */
export function useChatShell({
  selected,
  selectedRun,
  pageShown,
  surfaceOpen = false,
}: {
  selected: Selection;
  selectedRun: RunState | null;
  /** A mounted page's tab covers the centre. */
  pageShown: boolean;
  /** Settings or Stats cover the page: its keys are off. */
  surfaceOpen?: boolean;
}) {
  const { mode, setMode } = usePageMode();
  const nodeSelection = useEditStore((s) => s.selection);
  const setSelection = useEditStore((s) => s.setSelection);
  const editTab = useEditStore((s) => s.openTabs.find((t) => t.id === s.activeTabId));
  const runOfSelection = selectedRunOf(selected);
  const landed = useLandedNode((s) => s.landed);
  // A node the Run landed on by itself is no node named: the head follows the live node (CORE-489).
  const selectedNodeId = chosenNode(runOfSelection, nodeSelection.kind === "node" ? (nodeSelection.id ?? null) : null, landed);
  const run = selectedRun?.run_id === runOfSelection ? selectedRun : null;
  const tab = editTab?.runId === runOfSelection ? editTab : undefined;
  const shown = mode === "chat" && runOfSelection != null && !pageShown;
  return {
    shown,
    page: (runsPane: ReactNode, runsRail?: ReactNode) => (
      <ChatModePage
        run={run}
        selectedNodeId={selectedNodeId}
        runsPane={runsPane}
        runsRail={runsRail}
        hotkeys={!surfaceOpen}
        edges={tab?.pipeline.edges ?? null}
        loops={tab?.pipeline.loops}
        variables={tab?.pipeline.variables}
        loop={run && loopDecision(tab?.pipeline, run, loopAwaitingDecision(run))}
        onOpenCanvas={() => setMode("canvas")}
        onSelectNode={(id) => {
          // The node read names itself in the address: « Back » goes back to the one before (CORE-482).
          if (run) writeNodeAddress(run.run_id, chatNodeOf(run, selectedNodeId), id);
          if (run) useLandedNode.getState().forget(run.run_id);
          setSelection({ kind: "node", id });
        }}
      />
    ),
  };
}
