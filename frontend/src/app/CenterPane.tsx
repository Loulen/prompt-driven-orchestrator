import { Play, Workflow } from "lucide-react";
import TabBar from "../pipeline/components/TabBar";
import { useEditStore } from "../pipeline/store/editStore";
import MountedPageView from "../platform/components/MountedPageView";
import { useActivePage, useMountedPages } from "../platform/store/mountedPages";
import type { LibraryEntry } from "../pipeline/model/library";
import type { RunState } from "../shared/generated/RunState";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { Button, EmptyState } from "../shared/ui/kit";
import { whyNoRunAnywhere } from "../run/model/runCreationRights";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import type { Project } from "../workspace/model/project";
import type { useRunNavigation } from "./useRunNavigation";
import ChildRunBar from "./ChildRunBar";
import { lazyView } from "../shared/lib/lazyView";
import { isSessionPipeline } from "../session/model/sessionRun";

const SessionRunCenter = lazyView(() => import("../session/components/run/SessionRunCenter"));
const EditCanvas = lazyView(() => import("../pipeline/components/EditCanvas"));

/**
 * The center of the shell: the tab bar, the way back to a parent node
 * (#723) and the canvas of the active tab (the terminal of a Run de session,
 * which has no Pipeline to draw) — or, with no document open, an
 * icon, three words and New run. A
 * mounted page's tab, when shown, covers the canvas, which stays mounted
 * underneath so its viewport and sessions survive the switch; the other page
 * tabs keep their frames loaded, hidden, so an app keeps its state (CORE-595).
 */
export default function CenterPane({
  hasEditTab,
  orchestratorReturn,
  onBackToOrchestrator: handleBackToOrchestrator,
  libraryEntries,
  libraryRefused = null,
  refreshLibrary,
  infoPanelOpen,
  onToggleInfo: handleToggleInfo,
  onCloseInfo: handleCloseInfo,
  selectedRun,
  onSelectRun: handleSelectRun,
  rightPaneCollapsed,
  projects,
  runs = [],
  onNewRun,
}: {
  hasEditTab: boolean;
  orchestratorReturn: ReturnType<typeof useRunNavigation>["orchestratorReturn"];
  onBackToOrchestrator: () => void;
  libraryEntries: LibraryEntry[];
  /** CORE-248: why the caller may not read the library, `null` when it may. */
  libraryRefused?: string | null;
  refreshLibrary: () => void;
  infoPanelOpen: boolean;
  onToggleInfo: () => void;
  onCloseInfo: () => void;
  selectedRun: RunState | null;
  onSelectRun: (runId: string) => void;
  /** #949: whether the right pane is folded — the canvas re-frames on its toggle. */
  rightPaneCollapsed: boolean;
  /** The Projets the tab bar's validation indicator names. */
  projects: Project[];
  /** The Runs, for the name and status of their tabs. */
  runs?: RunListEntry[];
  /** The empty centre's action; absent, none. */
  onNewRun?: () => void;
}) {
  const pageTabs = useMountedPages((s) => s.tabs);
  const pageTabCount = pageTabs.length;
  // The home keeps the tabs open, none active: their strip stays.
  const docTabCount = useEditStore((s) => s.openTabs.length);
  const activePage = useActivePage();
  const sessionRunId = useEditStore((s) => {
    const tab = s.openTabs.find((t) => t.id === s.activeTabId);
    return tab?.runId != null && isSessionPipeline(tab.pipeline) ? tab.runId : null;
  });
  // CORE-5, CORE-205: New run greyed, with why, where no Projet allows creating a Run.
  const noRunReason = useRunCreationRightsStore((s) => whyNoRunAnywhere(s.rights));
  const placeholder = (
    <div className="sh-center-empty" data-testid="center-empty">
      <EmptyState
        icon={Workflow}
        action={
          onNewRun && (
            <Button
              icon={Play}
              onClick={onNewRun}
              disabledReason={noRunReason}
              data-testid="center-new-run"
            >
              New run
            </Button>
          )
        }
      >
        No document open
      </EmptyState>
    </div>
  );
  return hasEditTab || pageTabCount > 0 || docTabCount > 0 ? (
    <div className="flex h-full min-w-0 flex-col">
      <TabBar projects={projects} runs={runs} selectedRunId={selectedRun?.run_id ?? null} />
      {/* By name, not tab order: a dragged tab must not move its frame, which would reload it. */}
      {[...pageTabs].sort((a, b) => a.name.localeCompare(b.name)).map((page) => (
        <MountedPageView key={page.name} page={page} shown={page.name === activePage?.name} />
      ))}
      {!hasEditTab && !activePage && placeholder}
      {hasEditTab && (
        <div hidden={activePage != null} className="flex min-h-0 flex-1 flex-col">
          {orchestratorReturn && selectedRun?.run_id === orchestratorReturn.childRunId && (
            <ChildRunBar
              parentRunName={orchestratorReturn.parentRunName}
              nodeName={orchestratorReturn.nodeName}
              onBack={handleBackToOrchestrator}
            />
          )}
          {sessionRunId !== null ? (
            <SessionRunCenter
              key={sessionRunId}
              runId={sessionRunId}
              run={selectedRun?.run_id === sessionRunId ? selectedRun : null}
            />
          ) : (
            <EditCanvas
              libraryEntries={libraryEntries}
              libraryRefused={libraryRefused}
              onLibraryDelete={async (name) => {
                const { deleteFromLibrary: delLib } = await import("../pipeline/api/library");
                await delLib(name);
                refreshLibrary();
              }}
              infoOpen={infoPanelOpen}
              onToggleInfo={handleToggleInfo}
              onCloseInfo={handleCloseInfo}
              runState={selectedRun}
              onSelectRun={handleSelectRun}
              rightPaneCollapsed={rightPaneCollapsed}
            />
          )}
        </div>
      )}
    </div>
  ) : (
    placeholder
  );
}
