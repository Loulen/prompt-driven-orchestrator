import { useState } from "react";
import EditorModals from "../app/EditorModals";
import RightPane from "../app/RightPane";
import { useEditorHotkeys } from "../app/useEditorHotkeys";
import { useInfoPanel } from "../app/useInfoPanel";
import { useLibrary } from "../hooks/useLibrary";
import { useRightPaneRouter } from "../hooks/useRightPaneRouter";
import EditCanvas from "../pipeline/components/EditCanvas";
import TabBar from "../pipeline/components/TabBar";
import { deleteFromLibrary } from "../pipeline/api/library";
import { useEditStore } from "../pipeline/store/editStore";
import { useSelectedRunGestures } from "../run/store/gestureRightsStore";
import type { RunState } from "../shared/generated/RunState";
import Toaster from "../shared/ui/Toaster";

/** What the bar of tabs knows of the Projects and of the Runs. */
export type Bar = Pick<Parameters<typeof TabBar>[0] & object, "projects" | "runs">;

/** The editor as `App` mounts it: the tabs, the canvas and the right pane, wired the same way. */
export default function EditorHost({ run = null, bar = {}, ask = () => {} }: { run?: RunState | null; bar?: Bar; ask?: (what: string) => void }) {
  const tabs = useEditStore((s) => s.openTabs);
  const active = useEditStore((s) => s.activeTabId);
  const selection = useEditStore((s) => s.selection);
  const tab = tabs.find((t) => t.id === active);
  const failed = tabs.find((t) => t.saveError != null);
  const library = useLibrary();
  const info = useInfoPanel(failed);
  const ofRun = tab?.scope === "run";
  const [, setTrigger] = useState<string | null>(null);
  const pane = useRightPaneRouter({
    selection, editActiveTabId: active, tabRekey: useEditStore((s) => s.lastRekey), hasEditTab: tab != null, isRunTab: ofRun, selectedTriggerId: null,
    setSelectedTriggerId: setTrigger, triggerOpenedTabId: null, infoPanelOpen: info.infoPanelOpen, setInfoPanelOpen: info.setInfoPanelOpen, triggers: [], pipelines: [], selectedRun: run,
  });
  useSelectedRunGestures(run);
  const archived = run?.status === "archived";
  useEditorHotkeys(tab != null, ofRun && archived);
  return (
    <>
      <section data-testid="tabs">{tabs.length > 0 && <TabBar projects={bar.projects ?? []} runs={bar.runs ?? []} selectedRunId={run?.run_id ?? null} />}</section>
      <section data-testid="canvas">
        <EditCanvas
          libraryEntries={library.entries}
          libraryRefused={library.refused}
          onLibraryDelete={(name) => void deleteFromLibrary(name).then(library.refresh)}
          infoOpen={info.infoPanelOpen}
          onToggleInfo={info.handleToggleInfo}
          onCloseInfo={info.handleCloseInfo}
          runState={run}
          onSelectRun={(id) => ask(`open run ${id}`)}
          rightPaneCollapsed={pane.collapsed}
        />
      </section>
      <section data-testid="pane">
        <RightPane
          paneOwner={pane.paneOwner} selectedTrigger={null} triggerPromptRequired={false} firesRefreshKey={0} runNode={pane.runNode} editTab={tab} selectedRun={run} selectedNodeId={null}
          isArchived={archived} isActiveRunArchived={ofRun && archived} templateId={tab && !ofRun && !tab.version ? tab.id : null}
          infoPanelTab={info.infoPanelTab} onInfoPanelTabChange={info.setInfoPanelTab} infoPanelScrollToLine={info.infoPanelScrollToLine} onCloseInfo={info.handleCloseInfo}
          libraryEntries={library.entries} onLibraryChanged={() => void library.refresh()} landOnOrchestration={null} onSelectRun={(id) => ask(`open run ${id}`)} onOpenChildRun={(id) => ask(`open child run ${id}`)}
          onRefreshRun={() => ask("read the run again")} openSettings={(at) => ask(`open settings ${JSON.stringify(at)}`)}
        />
      </section>
      <EditorModals saveErrorTab={failed} onViewYaml={info.handleViewYaml} />
      <Toaster />
    </>
  );
}
