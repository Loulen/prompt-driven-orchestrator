import { useCallback, useState } from "react";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import { useLibrary } from "../hooks/useLibrary";
import { useSelectedRun } from "../run/store/useSelectedRun";
import { useSelectedRunGestures } from "../run/store/gestureRightsStore";
import { useDaemonSessions } from "../session/store/useDaemonSessions";
import { useRightPaneRouter } from "../hooks/useRightPaneRouter";
import UnifiedLeftPanel from "./UnifiedLeftPanel";
import NewRunModal from "../run/components/NewRunModal";
import { useUpdateStatus } from "../platform/store/useUpdateStatus";
import { useUpdateFlow } from "../platform/store/useUpdateFlow";
import TopBar from "./TopBar";
import { useTriggers } from "../trigger/store/useTriggers";
import { useTriggersPause } from "../trigger/store/useTriggersPause";
import Toaster from "../shared/ui/Toaster";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import { useEditStore } from "../pipeline/store/editStore";
import TourHost from "./tour/TourHost";
import {
  ResizablePanelGroup,
  ResizablePanel,
  ResizableHandle,
} from "../shared/ui/resizable";
import { useProjects, useRuns } from "./useAppData";
import { useSurfaces } from "./useSurfaces";
import { useAppTour } from "./useAppTour";
import { useRunNavigation } from "./useRunNavigation";
import { useMountedPageShell } from "./usePageLink";
import { useGuideNavigation } from "./useGuideNavigation";
import { contextRunOf, selectedPipelineOf, selectedRunOf, selectedTriggerOf } from "./selection";
import { useShellSelection } from "./useShellSelection";
import { useEditorHotkeys } from "./useEditorHotkeys";
import { useLaunchActions } from "./useLaunchActions";
import { useShellRefresh } from "./useShellRefresh";
import { useDaemonEvents } from "./useDaemonEvents";
import { useInfoPanel } from "./useInfoPanel";
import { useAssistantTarget } from "./useAssistantTarget";
import CenterPane from "./CenterPane";
import { useShellLayout } from "./useShellLayout";
import RightPane from "./RightPane";
import PausedFireConfirm from "./PausedFireConfirm";
import AppSurfaces from "./AppSurfaces";
import { updatesAvailable } from "../marketplace/model/listing";
import { useMarketplaceStore } from "../marketplace/store/marketplaceStore";
import { useMarketplaceSync } from "../marketplace/store/useMarketplaceSync";
import StatusBar from "./StatusBar";
import UpdateModals from "./UpdateModals";
import EditorModals from "./EditorModals";
import { usePaletteHostSync } from "./palette/usePaletteHostSync";
import { useWaitingAlerts } from "../run/store/useWaitingAlerts";

/** The app shell: the Runs, Triggers and Projets on the left, the canvas in the
 *  center, the inspector on the right, the status bar, and every global modal. */
export default function App() {
  const { status, subscribe } = useDaemonSocket();
  const { entries: libraryEntries, refused: libraryRefused, refresh: refreshLibrary } = useLibrary();
  const { runs, runsLoaded, anyRun, refresh: refreshRuns } = useRuns();
  const { sessions, refresh: refreshSessions } = useDaemonSessions();
  // #697: the daemon's cached version-check state, for the status-bar badge.
  const { status: updateStatus, refresh: refreshUpdateStatus } = useUpdateStatus();
  const { triggers, refresh: refreshTriggers } = useTriggers();
  const { projects, deleted: deletedProjects, refresh: refreshProjects } = useProjects();
  // #348: global Trigger pause, held here so the WS dispatcher can flip it live.
  const {
    paused: triggersPaused,
    setPaused: setTriggersPaused,
    toggle: handleTogglePause,
    hydrate: hydrateTriggersPause,
  } = useTriggersPause();
  const [selectedTriggerId, setSelectedTriggerId] = useState<string | null>(null);
  // #320: the tab id (=== pipeline_id) that selecting a Trigger opened in the
  // canvas. The reconciliation below reads it to tell the Trigger's OWN
  // openPipeline focus change apart from a genuine user canvas interaction.
  // State (not a ref) because the reconciliation reads it *during render*, and
  // it's always set alongside `selectedTriggerId` (which re-renders anyway), so
  // there's no extra render — while a ref read during render is a React
  // anti-pattern the compiler lint (`react-hooks/refs`) rejects.
  const [triggerOpenedTabId, setTriggerOpenedTabId] = useState<string | null>(null);
  const [selectedRunId, setSelectedRunId] = useState<string | null>(null);
  const { run: selectedRun, select: selectRun, refresh: refreshRun } = useSelectedRun();
  useSelectedRunGestures(selectedRun); // CORE-42: the gestures the view of a Run may offer
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const updates = useUpdateFlow(updateStatus, status);
  const { setChangelogOpen, setUpdateConfirmOpen } = updates;
  const surfaces = useSurfaces();
  const { openSettings, openStats } = surfaces;
  // The Marketplace's icon counts the installed extensions that have an update.
  useMarketplaceSync();
  const marketplaceBadge = updatesAvailable(useMarketplaceStore((s) => s.listings));
  const { tour, showWelcome, setTourOffered, startTourById, startFullTour, noteLaunchedRun } = useAppTour(
    runs,
    runsLoaded,
    selectedRun,
    anyRun,
  );
  // #341: bumped on every `trigger_fired` WS message so an open TriggerDetail
  // panel refetches its fire history (it otherwise only fetches on trigger.id).
  const [firesRefreshKey, setFiresRefreshKey] = useState(0);
  const selection = useEditStore((s) => s.selection);
  const openTabs = useEditStore((s) => s.openTabs);
  const editActiveTabId = useEditStore((s) => s.activeTabId);
  const editLastRekey = useEditStore((s) => s.lastRekey);
  // Merged /pipelines list — used to derive the selected trigger's prompt-required
  // signal for the guard dry-run caveat (#351).
  const pipelines = useEditStore((s) => s.pipelines);

  const editTab = openTabs.find((t) => t.id === editActiveTabId);
  // A mounted page's tab shown in the centre (its guide owns the right pane).
  const { activePage, guideShown } = useMountedPageShell(editActiveTabId, selectedTriggerId);
  const isEditingRun = editTab?.scope === "run";
  const hasEditTab = editTab != null;

  const assistantId = useAssistantTarget();

  // #315: an archived run is read-only — its worktree (and `pipeline.yaml`) is
  // gone, so any save would PUT into a 404. `isArchived` tracks the *selected*
  // run (drives the NodeDetailPanel + the archived aside below). The edit
  // affordances (Ctrl+S / undo-redo / the canvas) gate on the stricter
  // `isActiveRunArchived`: the ACTIVE tab must BE that archived run, so a
  // template tab stays editable while an archived run is merely selected.
  const isArchived = selectedRun?.status === "archived";
  const isActiveRunArchived =
    isEditingRun && editTab?.runId === selectedRun?.run_id && isArchived;
  const saveErrorTab = openTabs.find((t) => t.saveError != null);
  // What the info panel offers (#938): a Run's tabs, or a template's Assistant.
  const infoHasRun = isEditingRun && selectedRun != null;
  const info = useInfoPanel(saveErrorTab, { hasRun: infoHasRun, hasAssistant: !infoHasRun && !!assistantId });
  const { infoPanelOpen, setInfoPanelOpen, handleCloseInfo } = info;

  // The Trigger backing the right-panel detail view (#162), the pane-owner
  // precedence (#247), the two render-time reconciliations (#320 canvas-reclaim,
  // #385 info auto-close), and the synthesized pending run-pane node all live in
  // useRightPaneRouter (#359). It runs the setState-during-render reconciliations
  // in-body here (App owns `selectedTriggerId`/`infoPanelOpen`, passed in with
  // their setters) so no stale frame of a shadowed panel is painted.
  const launch = useLaunchActions({
    triggers,
    triggersPaused,
    selectRun,
    setSelectedTriggerId,
    setSelectedRunId,
    setSelectedNodeId,
    setTriggerOpenedTabId,
  });
  const { openNewRunModal, handleCloseNewRunModal } = launch;

  const { paneOwner, selectedTrigger, triggerPromptRequired, runNode, collapsed: rightPaneCollapsed } =
    useRightPaneRouter({
      selection,
      editActiveTabId,
      tabRekey: editLastRekey,
      hasEditTab,
      isRunTab: isEditingRun,
      selectedNodeId,
      selectedTriggerId,
      setSelectedTriggerId,
      triggerOpenedTabId,
      infoPanelOpen,
      setInfoPanelOpen,
      triggers,
      pipelines,
      selectedRun,
      pageOpen: activePage != null,
      guideShown,
    });

  useShellRefresh({
    status,
    selectedRun,
    refreshRuns,
    refreshSessions,
    refreshTriggers,
    refreshProjects,
    hydrateTriggersPause,
    refreshUpdateStatus,
  });

  const {
    orchestratorReturn,
    landOnOrchestration,
    handleSelectRun,
    handleOpenChildRun,
    handleBackToOrchestrator,
  } = useRunNavigation({
    selectedRun,
    selectRun,
    setSelectedTriggerId,
    setSelectedRunId,
    setSelectedNodeId,
  });

  // The Sélection (CORE-376): the highlight, the Presence, the address, the way home.
  const { selected, handleHome } = useShellSelection({
    editTab, pageShown: activePage != null, selectedTriggerId, triggerOpenedTabId, selectedRunId,
    setSelectedRunId, setSelectedTriggerId, setSelectedNodeId, selectRun,
    closeSurfaces: surfaces.closeSurfaces, openStats, handleSelectRun, setInfoPanelOpen,
  });
  const guideNavigation = useGuideNavigation(runs, handleSelectRun);

  const handleRunCreated = useCallback(
    (runId: string) => {
      refreshRuns();
      handleSelectRun(runId);
    },
    [refreshRuns, handleSelectRun],
  );

  useEditorHotkeys(hasEditTab, isActiveRunArchived);

  const bumpFiresRefreshKey = useCallback(() => setFiresRefreshKey((v) => v + 1), []);
  useDaemonEvents({
    subscribe,
    selectedTriggerId,
    refreshRuns,
    refreshRun,
    refreshSessions,
    refreshTriggers,
    refreshProjects,
    setTriggersPaused,
    refreshTriggersPaused: hydrateTriggersPause,
    bumpFiresRefreshKey,
  });

  useWaitingAlerts({ subscribe, runs, leaveSurfaces: surfaces.closeSurfaces });
  const { layout, rightPane, frozen, left, center, right } = useShellLayout(rightPaneCollapsed);

  // CORE-112: what the command field lists and acts on.
  usePaletteHostSync(
    { runs, triggers, openRun: handleSelectRun, openTrigger: launch.handleSelectTrigger, openNewRunModal, openSettings, openStats, closeSurfaces: surfaces.closeSurfaces },
    { selectedTrigger, selectedRun, editTab, canvas: selection, pipelines },
  );

  return (
    <>
    {/* ADR-0081 #29: every extension contribution receives the selected Run and its Projet. */}
    <ExtensionContextProvider selectedRun={contextRunOf(selected, selectedRun, activePage != null)} runs={runs} projects={projects}>
    <div className="flex h-full flex-col bg-surface-0 text-text">
      <TopBar {...surfaces.topBar} marketplaceBadge={marketplaceBadge} onNewRun={() => openNewRunModal({ kind: "run" })} onHome={handleHome} />
      <main className="min-h-0 flex-1">
        <ResizablePanelGroup
          orientation="horizontal"
          defaultLayout={layout.defaultLayout}
          onLayoutChanged={layout.onLayoutChanged}
          // #44: no resizing under an enlarged node terminal.
          disabled={frozen}
        >
          <ResizablePanel {...left} id="left">
            <UnifiedLeftPanel
              runs={runs}
              selectedRunId={selectedRunOf(selected)}
              selectedRunArchived={isArchived && selectedRun?.run_id === selectedRunOf(selected)}
              onSelectRun={handleSelectRun}
              onNewRun={() => openNewRunModal({ kind: "run" })}
              triggers={triggers}
              selectedTriggerId={selectedTriggerOf(selected)}
              selectedPipelineId={selectedPipelineOf(selected)}
              onSelectTrigger={launch.handleSelectTrigger}
              onNewTrigger={() => openNewRunModal({ kind: "new-trigger" })}
              onTriggersChanged={refreshTriggers}
              onRunNowTrigger={launch.handleRunNowTrigger}
              onEditTrigger={(t) => openNewRunModal({ kind: "edit-trigger", trigger: t })}
              triggersPaused={triggersPaused}
              onTogglePause={handleTogglePause}
              projects={projects}
              deletedProjects={deletedProjects}
              onOpenProjectSettings={(project) =>
                openSettings({ category: "projects", section: "projects", project })
              }
            />
          </ResizablePanel>

          <ResizableHandle />

          <ResizablePanel {...center} id="center">
            <CenterPane
              hasEditTab={hasEditTab}
              orchestratorReturn={orchestratorReturn}
              onBackToOrchestrator={handleBackToOrchestrator}
              libraryEntries={libraryEntries}
              libraryRefused={libraryRefused}
              refreshLibrary={refreshLibrary}
              infoPanelOpen={info.infoActive}
              assistantActive={info.assistantActive}
              onToggleInfo={info.handleToggleInfo}
              onCloseInfo={handleCloseInfo}
              onOpenAssistant={info.handleToggleAssistant}
              selectedRun={selectedRun}
              onSelectRun={handleSelectRun}
              rightPaneCollapsed={rightPaneCollapsed}
              projects={projects}
              runs={runs}
              onNewRun={() => openNewRunModal({ kind: "run" })}
            />
          </ResizablePanel>

          {/* #949: no handle while collapsed — the pane cannot be dragged out.
              `invisible`, not `hidden`: a display:none separator has an empty
              rect, which breaks the library's hit regions for the OTHER handle. */}
          <ResizableHandle
            id="right-pane-handle"
            disabled={rightPaneCollapsed}
            className={rightPaneCollapsed ? "invisible" : undefined}
          />

          <ResizablePanel
            {...right}
            collapsible={rightPane.collapsible}
            panelRef={rightPane.panelRef}
            id="right"
            data-collapsed={rightPaneCollapsed || undefined}
          >
            <RightPane
              paneOwner={paneOwner}
              selectedTrigger={selectedTrigger}
              triggerPromptRequired={triggerPromptRequired}
              firesRefreshKey={firesRefreshKey}
              onRunNowTrigger={launch.handleRunNowTrigger}
              onEditTrigger={(t) => openNewRunModal({ kind: "edit-trigger", trigger: t })}
              projects={projects}
              runNode={runNode}
              editTab={editTab}
              selectedRun={selectedRun}
              selectedNodeId={selectedNodeId}
              isArchived={isArchived}
              isActiveRunArchived={isActiveRunArchived}
              assistantId={assistantId}
              infoPanelTab={info.infoPanelTab}
              onInfoPanelTabChange={info.setInfoPanelTab}
              infoPanelScrollToLine={info.infoPanelScrollToLine}
              onCloseInfo={handleCloseInfo}
              libraryEntries={libraryEntries}
              onLibraryChanged={refreshLibrary}
              landOnOrchestration={landOnOrchestration}
              onSelectRun={handleSelectRun}
              onOpenChildRun={handleOpenChildRun}
              onRefreshRun={refreshRun}
              openSettings={openSettings}
              activePage={activePage}
              guideNavigation={guideNavigation}
            />
          </ResizablePanel>
        </ResizablePanelGroup>
      </main>
      <StatusBar
        status={status}
        sessions={sessions}
        update={updateStatus}
        onOpenVersion={() => setChangelogOpen(true)}
      />
      <NewRunModal
        open={launch.newRunModalOpen}
        onClose={handleCloseNewRunModal}
        onCreated={(runId) => {
          noteLaunchedRun(runId);
          handleCloseNewRunModal();
          handleRunCreated(runId);
        }}
        openIntent={launch.openIntent}
        onTriggerSaved={refreshTriggers}
        // #691: the one programmatic door into Settings from New Run — lands on the section,
        // pulses it once; New Run stays mounted underneath.
        onManageStagingProfiles={() =>
          openSettings({ category: "sandbox", section: "staging-profiles" })
        }
        // #824: the one thing a tour cannot do by observing — the training repo is
        // not in recents (nothing has run in it), so the step that says "click the
        // magnifier" also says where it opens. Undefined outside a tour.
        repoExplorerStartPath={tour.view?.step?.explorerStart}
      />
      <AppSurfaces
        surfaces={surfaces}
        liveSessions={sessions.live}
        onSessionsSaved={refreshSessions}
        onOpenChangelog={() => setChangelogOpen(true)}
        onRequestUpdate={() => setUpdateConfirmOpen(true)}
        onStartTour={startTourById}
        onStartFullTour={startFullTour}
        projects={{ projects, runs, onChanged: refreshProjects }}
        entities={{ runs, triggers, projects }}
      />
      {/* After the full-window surfaces, which it must paint over. */}
      <UpdateModals updateStatus={updateStatus} flow={updates} openSettings={openSettings} />
      <PausedFireConfirm launch={launch} />
      <EditorModals
        saveErrorTab={saveErrorTab}
        onViewYaml={info.handleViewYaml}
      />
      {/* #823 — the Projecteur, the tour popover, the welcome modal and the two
          end cards. Mounted last so it paints over every surface above. */}
      <TourHost
        controller={tour}
        showWelcome={showWelcome}
        onWelcomeAnswered={() => setTourOffered(true)}
        onOpenTutorials={() => openSettings({ category: "general", section: "tutorials" })}
      />
      <Toaster />
    </div>
    </ExtensionContextProvider>
    </>
  );
}
