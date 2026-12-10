import { create } from "zustand";
import { useEditStore } from "../../pipeline/store/editStore";

/**
 * The node the app selected by itself on a Run, as opposed to one a person
 * chose: its Nœud d'atterrissage (CONTEXT.md), or the live node the shell
 * snaps to when nothing is selected. The address does not name it. The Mode
 * Chat reads such a node as no node named, so its head follows the live node
 * as the Run moves on (CORE-489). The marker lasts while the Sélection stays on
 * that node: any other Sélection forgets it, and so does a gesture that names
 * the node itself (a link toward it, a pick in the Mode Chat).
 */
/** Per Run (each Run's tab keeps its own Sélection), the node the app chose there. */
export type LandedNodes = Readonly<Record<string, string>>;

interface LandedNodeState {
  landed: LandedNodes;
  land: (runId: string, nodeId: string) => void;
  /** Forget the Run's marker; every Run's without one. */
  forget: (runId?: string) => void;
}

export const useLandedNode = create<LandedNodeState>((set) => ({
  landed: {},
  land: (runId, nodeId) => set((s) => ({ landed: { ...s.landed, [runId]: nodeId } })),
  forget: (runId) =>
    set((s) => {
      if (runId === undefined) return { landed: {} };
      if (!(runId in s.landed)) return s;
      const rest = { ...s.landed };
      delete rest[runId];
      return { landed: rest };
    }),
}));

// One place forgets the marker: the Sélection of a Run's tab leaving the node the app chose, whoever
// moves it. A tab switch only brings back the other tab's own Sélection: nothing is forgotten.
useEditStore.subscribe((state, previous) => {
  if (state.selection === previous.selection || state.activeTabId !== previous.activeTabId) return;
  const runId = state.openTabs.find((t) => t.id === state.activeTabId)?.runId;
  if (!runId) return;
  const nodeId = useLandedNode.getState().landed[runId];
  if (nodeId === undefined) return;
  const { selection } = state;
  if (selection.kind !== "node" || selection.id !== nodeId) useLandedNode.getState().forget(runId);
});

/** The node the Sélection names for `runId`, unless the app chose it by itself. */
export function chosenNode(runId: string | null, selectedNodeId: string | null, landed: LandedNodes): string | null {
  if (selectedNodeId && runId && landed[runId] === selectedNodeId) return null;
  return selectedNodeId;
}
