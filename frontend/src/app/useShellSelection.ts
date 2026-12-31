import { useCallback, useEffect, useRef } from "react";
import { dismissTransientOverlays } from "../lib/overlays";
import type { PipelineScope } from "../pipeline/model/pipeline";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { askCenterSoon } from "../pipeline/store/centerAsk";
import { useMountedPages } from "../platform/store/mountedPages";
import { usePresences } from "../run/store/presences";
import { parsePipelineLink, usePages, type PipelineTarget } from "../shared/extensions/deepLink";
import { setSignInReturnLink } from "../shared/http/signIn";
import { addressOf, isBareAddress, selectedRunOf, selectionOf, type Selection } from "./selection";
import type { OpenRunOptions } from "./useRunNavigation";
import { useLinkedNodeSelection, useRunLink, useSelectLeavingSurfaces } from "./useRunLink";
import { usePageLink } from "./usePageLink";
import { usePendingScreen, usePipelineLink } from "./usePipelineLink";
import { useStatsTabLink } from "./useStatsTabLink";
import type { StatsOpenIntent } from "../settings/components/SettingsSurface";
import { useAddressFollowsSelection, useSelectionLinks, writeAddress } from "./useSelectionAddress";

export interface ShellSelectionSources {
  editTab: OpenPipeline | undefined;
  /** The mounted page whose tab is the one shown in the centre, if any. */
  shownPage: string | null;
  selectedTriggerId: string | null;
  triggerOpenedTabId: string | null;
  selectedRunId: string | null;
  setSelectedRunId: (runId: string | null) => void;
  setSelectedTriggerId: (triggerId: string | null) => void;
  setSelectedNodeId: (nodeId: string | null) => void;
  selectRun: (runId: string | null) => void;
  closeSurfaces: (then?: () => void) => void;
  /** Opens Stats, for its tab's deep link. */
  openStats: (intent: StatsOpenIntent) => void;
  handleSelectRun: (runId: string, options?: OpenRunOptions) => Promise<void>;
  setInfoPanelOpen: (open: boolean) => void;
}

/**
 * The Sélection in the app shell (CONTEXT.md, ADR « l'adresse suit la
 * Sélection »): derived from the active tab of the canvas, it names the one row
 * highlighted, the Run the Presence is on and the address, which follows it.
 * The links (`#/runs/…`, `#/pipelines/<scope>/<id>`, `#/pipelines/<name>`, the bare address) open
 * their Sélection, `#/pages/<name>` its page; the mark of the Marque and Home lead to the home.
 */
export function useShellSelection({
  editTab,
  shownPage,
  selectedTriggerId,
  triggerOpenedTabId,
  selectedRunId,
  setSelectedRunId,
  setSelectedTriggerId,
  setSelectedNodeId,
  selectRun,
  closeSurfaces,
  openStats,
  handleSelectRun,
  setInfoPanelOpen,
}: ShellSelectionSources): { selected: Selection; handleHome: () => void } {
  const selected = selectionOf({
    activeTab: editTab,
    shownPage,
    triggerId: selectedTriggerId,
    triggerTabId: triggerOpenedTabId,
  });
  const selectionRunId = selectedRunOf(selected);
  const address = addressOf(selected, shownPage);
  const addressRef = useRef(address);
  useEffect(() => {
    addressRef.current = address;
  }, [address]);
  const pageOwnsAddress = usePages((s) => s.open != null || s.requested != null);

  // CORE-1: `#/runs/<id>` selects the Run, from the address bar or an extension;
  // `#/runs/<id>/nodes/<node>[/iter/<n>]` its node too, its detail shown (the
  // Pipeline info gives way), at that iteration (CORE-203).
  const currentAddress = useCallback(() => addressRef.current, []);
  // A link followed on Settings or Stats leaves them first, so its Run is on screen (CORE-396).
  useRunLink(
    useSelectLeavingSurfaces(closeSurfaces, handleSelectRun),
    useLinkedNodeSelection(setInfoPanelOpen),
    currentAddress,
  );
  // API 0.12: the daemon knows which Run this tab shows (the Presences): the Run of the Sélection.
  usePresences(selectionRunId);
  // CORE-2: a lost session comes back to the Sélection this way.
  useEffect(() => {
    setSignInReturnLink(address || null);
    return () => setSignInReturnLink(null);
  }, [address]);

  // A Run tab activated in the strip is the Run selected: its state and its panel follow.
  const selectedRunIdRef = useRef(selectedRunId);
  useEffect(() => {
    selectedRunIdRef.current = selectedRunId;
  }, [selectedRunId]);
  useEffect(() => {
    if (selectionRunId == null || selectionRunId === selectedRunIdRef.current) return;
    setSelectedRunId(selectionRunId);
    selectRun(selectionRunId);
    setSelectedNodeId(null);
  }, [selectionRunId, selectRun, setSelectedRunId, setSelectedNodeId]);

  // The home (the mark of the Marque, Home, the bare address): the extension
  // page and the surfaces close, no tab stays active, nothing is selected.
  const leaveTabs = useEditStore((s) => s.leaveTabs);
  const goHome = useCallback(() => {
    usePages.setState({ open: null, requested: null });
    dismissTransientOverlays();
    closeSurfaces(() => {
      useMountedPages.getState().showPage(null);
      setSelectedTriggerId(null);
      setSelectedRunId(null);
      setSelectedNodeId(null);
      selectRun(null);
      leaveTabs();
    });
  }, [closeSurfaces, leaveTabs, selectRun, setSelectedTriggerId, setSelectedRunId, setSelectedNodeId]);
  const handleHome = useCallback(() => {
    goHome();
    if (!isBareAddress(window.location.hash)) writeAddress("", "push");
  }, [goHome]);

  // `#/pipelines/<scope>/<id>`: the Pipeline of that scope opens in its tab, as a click in its list would.
  const loadPipelines = useEditStore((s) => s.loadPipelines);
  const openPipeline = useEditStore((s) => s.openPipeline);
  const lastLink = useRef(0);
  const openPipelineLink = useCallback(
    async ({ scope, id }: PipelineTarget) => {
      const attempt = ++lastLink.current;
      const stillAsked = askCenterSoon();
      await loadPipelines();
      // A link left meanwhile (another opening, « Back ») is not followed: done, nothing to say.
      const still = parsePipelineLink(window.location.hash);
      if (still?.scope !== scope || still.id !== id || attempt !== lastLink.current) return true;
      // Something else asked for meanwhile, still opening: the address is given back too.
      if (!stillAsked()) {
        writeAddress(currentAddress(), "replace");
        return true;
      }
      const listed = useEditStore.getState().pipelines.some((p) => p.id === id && p.scope === scope);
      if (!listed) return false;
      usePages.setState({ open: null, requested: null });
      dismissTransientOverlays();
      useMountedPages.getState().showPage(null);
      setSelectedTriggerId(null);
      await openPipeline(id, scope as PipelineScope);
      return true;
    },
    [currentAddress, loadPipelines, openPipeline, setSelectedTriggerId],
  );
  useSelectionLinks({ openPipeline: openPipelineLink, goHome, address });
  // `#/pipelines/<name>` (an extension's `pipelineLink`): every surface gives
  // way to the template of that Pipeline of the library, whose Sélection
  // address takes the link's place; unknown, the Sélection's stays.
  usePipelineLink(closeSurfaces, currentAddress);
  // `#/pages/<name>`: the mounted page opens in its tab.
  usePageLink(currentAddress);
  // `#/ext/<extension>/stats/tab/<path>`: Stats on the extension's tab, with
  // the path, over the Sélection, whose address takes the link's place.
  useStatsTabLink(openStats, currentAddress);
  // « Back to <tab> » from a Pipeline a link opened: Stats again, over the Sélection reached.
  usePendingScreen(address);
  useAddressFollowsSelection(address, pageOwnsAddress);

  return { selected, handleHome };
}
