import type { ReactNode } from "react";
import { usePageMode } from "../hooks/usePageMode";
import ChatModePage from "../run/components/chat/ChatModePage";
import type { RunState } from "../shared/generated/RunState";
import { useEditStore } from "../pipeline/store/editStore";
import { selectedRunOf, type Selection } from "./selection";
import { writeNodeAddress } from "./useSelectionAddress";
import { chatNodeOf } from "../run/model/chatNode";

/**
 * The Mode Chat in the shell (CONTEXT.md « Mode Chat », CORE-461): shown when
 * the device's mode is Chat and the Sélection is a Run (it presents that
 * Sélection, at its address; the home and the pipelines stay in the Mode
 * Canvas's shell). Gives the top bar's two ways between the modes, and the
 * page to put in place of the canvas panes.
 */
export function useChatShell({
  selected,
  selectedRun,
  pageShown,
}: {
  selected: Selection;
  selectedRun: RunState | null;
  /** A mounted page's tab covers the centre. */
  pageShown: boolean;
}) {
  const { mode, setMode } = usePageMode();
  const nodeSelection = useEditStore((s) => s.selection);
  const setSelection = useEditStore((s) => s.setSelection);
  const editTab = useEditStore((s) => s.openTabs.find((t) => t.id === s.activeTabId));
  const runOfSelection = selectedRunOf(selected);
  const shown = mode === "chat" && runOfSelection != null && !pageShown;
  return {
    shown,
    topBarProps: {
      onChatMode: runOfSelection != null && !shown ? () => setMode("chat") : undefined,
      onCanvasMode: shown ? () => setMode("canvas") : undefined,
    },
    page: (runsPane: ReactNode) => (
      <ChatModePage
        run={selectedRun?.run_id === runOfSelection ? selectedRun : null}
        selectedNodeId={nodeSelection.kind === "node" ? (nodeSelection.id ?? null) : null}
        runsPane={runsPane}
        edges={editTab?.runId === runOfSelection ? editTab.pipeline.edges : null}
        onOpenCanvas={() => setMode("canvas")}
        onSelectNode={(id) => {
          // The node read names itself in the address: « Back » goes back to the one before (CORE-482).
          const run = selectedRun?.run_id === runOfSelection ? selectedRun : null;
          if (run) writeNodeAddress(run.run_id, chatNodeOf(run, nodeSelection.kind === "node" ? (nodeSelection.id ?? null) : null), id);
          setSelection({ kind: "node", id });
        }}
      />
    ),
  };
}
