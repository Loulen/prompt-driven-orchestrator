import { useCallback, useEffect, useRef, useState } from "react";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { RunState } from "../shared/generated/RunState";
import { useEditStore } from "../pipeline/store/editStore";
import { useMountedPages } from "../platform/store/mountedPages";
import { landingNode } from "../run/model/orchestration";
import { loopAwaitingDecision } from "../pipeline/model/loopDecision";
import { useLandedNode } from "../run/store/landedNode";
import { showArchivedRow } from "../run/store/runsList/archivedRunRows";

/** What a navigation to a Run clears of the shell's other selections. */
export interface RunNavigationTargets {
  selectedRun: RunState | null;
  selectedRunId: string | null;
  /** The Runs of the list, which leaves the archived ones out. */
  runs: RunListEntry[];
  selectRun: (runId: string | null) => void;
  setSelectedTriggerId: (triggerId: string | null) => void;
  setSelectedRunId: (runId: string | null) => void;
  setSelectedNodeId: (nodeId: string | null) => void;
}

/** How a Run is opened: `land: false` when the gesture names the node itself. */
export interface OpenRunOptions {
  land?: boolean;
}

/** The Run whose tab is the active one, if any. */
export function shownRunId(): string | null {
  const { openTabs, activeTabId } = useEditStore.getState();
  return openTabs.find((t) => t.id === activeTabId)?.runId ?? null;
}

/**
 * Selecting a Run, on its Nœud d'atterrissage (CONTEXT.md), and the way back
 * from a child run opened in an Orchestration tab (#723).
 */
export function useRunNavigation({
  selectedRun,
  selectedRunId,
  runs,
  selectRun,
  setSelectedTriggerId,
  setSelectedRunId,
  setSelectedNodeId,
}: RunNavigationTargets) {
  const openRunPipeline = useEditStore((s) => s.openRunPipeline);
  const selection = useEditStore((s) => s.selection);
  const setSelection = useEditStore((s) => s.setSelection);
  // #723 — the way back from a child run opened in an Orchestration tab: parent
  // run + parent node (any node with child runs). Declared before `handleSelectRun`, which clears
  // both on any navigation — the bar's visibility is derived (child run's tab
  // in front), so no effect ever needs to reconcile them.
  const [orchestratorReturn, setOrchestratorReturn] = useState<{
    parentRunId: string;
    parentRunName: string;
    nodeId: string;
    nodeName: string;
    childRunId: string;
  } | null>(null);
  // One-shot landing: set by the back gesture, consumed by the remount of the
  // parent node's NodeDetailPanel (I/O stays the default everywhere else).
  const [landOnOrchestration, setLandOnOrchestration] = useState<string | null>(null);
  // The Nœud d'atterrissage: the Run just opened, whose node to select once
  // its state and its tab are the ones shown. One-shot, consumed at once.
  const landOn = useRef<string | null>(null);
  const [landingRequest, setLandingRequest] = useState(0);
  const listed = useRef(runs);
  useEffect(() => {
    listed.current = runs;
  }, [runs]);
  const selectedId = useRef(selectedRunId);
  useEffect(() => {
    selectedId.current = selectedRunId;
  }, [selectedRunId]);

  const handleSelectRun = useCallback(
    async (runId: string, options?: OpenRunOptions) => {
      // #723: any navigation away from the child run ends the back-bar story
      // and any pending Orchestration-tab landing — both are one gesture old.
      // (Purely derived visibility does the rest: the bar only ever renders
      // while the child run's tab is the one in front.)
      setOrchestratorReturn(null);
      setLandOnOrchestration(null);
      // A gesture that names the node itself: the node it selects is chosen, not landed.
      if (options?.land === false) useLandedNode.getState().forget(runId);
      landOn.current = options?.land === false ? null : runId;
      setLandingRequest((n) => n + 1);
      // A Run takes the center back from a mounted page's tab (which stays open).
      useMountedPages.getState().showPage(null);
      setSelectedTriggerId(null);
      setSelectedRunId(runId);
      selectRun(runId);
      setSelectedNodeId(null);
      // Not listed, so archived or not known yet: its archived row says its name
      // and what it ended on, which its tab shows from the start (CORE-706).
      const row = listed.current.some((r) => r.run_id === runId) ? null : showArchivedRow(runId);
      await openRunPipeline(runId, row?.known);
      row?.release();
      // Given up for the Run tab still shown: that Run is the one selected again.
      const shown = shownRunId();
      if (!shown || shown === runId || selectedId.current !== runId) return;
      setSelectedRunId(shown);
      selectRun(shown);
    },
    [
      selectRun,
      openRunPipeline,
      setOrchestratorReturn,
      setLandOnOrchestration,
      setSelectedTriggerId,
      setSelectedRunId,
      setSelectedNodeId,
    ],
  );

  // #723 — opening a child run from the Orchestration tab: record the way back
  // (parent run + parent node) once the navigation has STARTED, so the shared
  // `handleSelectRun`'s clear does not wipe it, and without waiting for its
  // end: any navigation meanwhile clears it or records its own.
  const handleOpenChildRun = useCallback(
    async (childRunId: string) => {
      if (!selectedRun || selection.kind !== "node" || !selection.id) return;
      const entry = {
        parentRunId: selectedRun.run_id,
        parentRunName: selectedRun.name || selectedRun.pipeline_name,
        nodeId: selection.id,
        nodeName:
          selectedRun.node_defs?.find((d) => d.id === selection.id)?.name ?? selection.id,
        childRunId,
      };
      const opening = handleSelectRun(childRunId);
      setOrchestratorReturn(entry);
      await opening;
    },
    [selectedRun, selection, handleSelectRun, setOrchestratorReturn],
  );
  // A Run opens on the node that needs a look (its banner at once): the one
  // waiting for someone, else a failed one, else a running one; else nothing
  // is selected and the Run's panel shows. Once, as soon as its state and its
  // tab are the ones shown; a node the user selected meanwhile wins, and no
  // live update ever selects again.
  const activeRunTab = useEditStore((s) => s.openTabs.find((t) => t.id === s.activeTabId)?.runId ?? null);
  useEffect(() => {
    const runId = landOn.current;
    if (!runId || selectedRun?.run_id !== runId || activeRunTab !== runId) return;
    landOn.current = null;
    // A Run that waits for a loop opens on its Info tab, where its banner is, even
    // when a node beside the loop is at work: the one the app chose on an earlier
    // visit gives way.
    if (loopAwaitingDecision(selectedRun)) {
      const landed = useLandedNode.getState().landed[runId];
      if (landed !== undefined && selection.id === landed) setSelection({ kind: "none", id: null });
      return;
    }
    const nodeId = landingNode(selectedRun);
    const nodeSelected = selection.kind === "node" && selection.id != null && selection.id in selectedRun.nodes;
    if (nodeId && !nodeSelected) {
      setSelection({ kind: "node", id: nodeId });
      useLandedNode.getState().land(runId, nodeId);
    }
  }, [landingRequest, activeRunTab, selectedRun, selection.kind, selection.id, setSelection]);
  const handleBackToOrchestrator = useCallback(async () => {
    if (!orchestratorReturn) return;
    const { parentRunId, nodeId } = orchestratorReturn;
    await handleSelectRun(parentRunId, { land: false });
    // Something else opened while the parent loaded keeps the center.
    if (shownRunId() !== parentRunId) return;
    // One-shot landing: the panel remounts on this selection and seeds its
    // detail tab from it — two gestures deep, two gestures back.
    setLandOnOrchestration(nodeId);
    setSelection({ kind: "node", id: nodeId });
  }, [orchestratorReturn, handleSelectRun, setSelection, setLandOnOrchestration]);

  return {
    // Over the child Run's own tab only: the Run stays the selected one under a pipeline.
    orchestratorReturn: orchestratorReturn?.childRunId === activeRunTab ? orchestratorReturn : null,
    landOnOrchestration,
    handleSelectRun,
    handleOpenChildRun,
    handleBackToOrchestrator,
  };
}
