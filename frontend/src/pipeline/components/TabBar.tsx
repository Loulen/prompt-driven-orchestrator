import { useCallback, useRef, useState } from "react";
import { BadgeCheck, MessagesSquare, Save } from "lucide-react";
import { usePageMode } from "../../hooks/usePageMode";
import { useEditStore } from "../store/editStore";
import { useTabRuns } from "../store/useTabRuns";
import { hasUnsavedWork, isTabLocked } from "../store/editState";
import type { OpenPipeline } from "../store/editState";
import ConfirmCloseTabsModal from "./ConfirmCloseTabsModal";
import RunSaveGroup from "./RunSaveGroup";
import ValidationIndicator from "./ValidationIndicator";
import ValidatePipelineModal from "./ValidatePipelineModal";
import SaveVersionModal from "./SaveVersionModal";
import { validationOf } from "../model/pipelineValidation";
import { lastVersionOf } from "../model/versions";
import type { Project } from "../../workspace/model/project";
import { PageTabActions, PageTabButtons } from "../../platform/components/PageTabs";
import { useMountedPages } from "../../platform/store/mountedPages";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { Button, IconButton, Tooltip, usePending } from "../../shared/ui/kit";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";
import { useOverflowing } from "../../hooks/useOverflowing";
import { useActiveTabInView } from "../../hooks/useActiveTabInView";
import { SESSIONS_HIDDEN } from "../../run/model/listedSessions";
import { useListedSessions } from "../../run/store/runsList/useListedSessions";
import { isSessionPipeline } from "../../session/model/sessionRun";
import TabContextMenu from "./TabContextMenu";
import { OpenTabsMenu, TabKind, TabLabel } from "./TabParts";
import { tabTitle } from "./tabTitle";
import { DocTab } from "../../shared/ui/DocTab";
import { useTabDrag } from "../../shared/ui/useTabDrag";

/**
 * The tab bar of the centre, editor style: one tab per open Run, pipeline and
 * mounted page (the active one on the canvas colour, a ruby line on top),
 * scrolled sideways when they overflow, with a menu of them all; drag a tab to
 * reorder it. On the right, what the active tab offers: Validate and Save,
 * and on a Run's tab the switch to its Mode Chat (CORE-481), at the end of
 * the row like the Mode Chat's switch at the end of the thread's head.
 */
export default function TabBar({
  projects = [],
  runs = [],
  selectedRunId = null,
}: {
  /** The Projets the validation indicator names. */
  projects?: Project[];
  /** The Runs, for the name and the status of a Run's tab. */
  runs?: RunListEntry[];
  /** The Run of the Sélection: the Mode Chat presents it, so its tab offers the switch. */
  selectedRunId?: string | null;
} = {}) {
  const openTabs = useEditStore((s) => s.openTabs);
  const activeTabId = useEditStore((s) => s.activeTabId);
  const setActiveTab = useEditStore((s) => s.setActiveTab);
  const closeTabs = useEditStore((s) => s.closeTabs);
  const moveTab = useEditStore((s) => s.moveTab);
  const movePage = useMountedPages((s) => s.movePage);
  const drag = useTabDrag((group, id, index) => (group === "page" ? movePage(id, index) : moveTab(id, index)));
  const listRef = useRef<HTMLDivElement>(null);
  const overflowing = useOverflowing(listRef);
  const save = useEditStore((s) => s.save);
  const requestSave = useEditStore((s) => s.requestSave);
  // Save: busy until the daemon answers a direct save (a shared draft opens its window at once).
  const saving = usePending();
  const saveVersionFor = useEditStore((s) => s.saveVersionFor);
  const closeSaveVersion = useEditStore((s) => s.closeSaveVersion);
  const lastSavedAt = useEditStore((s) => s.lastSavedAt);

  const pipelines = useEditStore((s) => s.pipelines);
  const loadPipelines = useEditStore((s) => s.loadPipelines);
  // A mounted page's tab shown in the center: no pipeline tab is the active one.
  const pageTabCount = useMountedPages((s) => s.tabs.length);
  const activePage = useMountedPages((s) => s.active);
  const showPage = useMountedPages((s) => s.showPage);
  // The Validate modal of the active Pipeline tab (CONTEXT.md « Pipeline validé »).
  const [validateOpen, setValidateOpen] = useState(false);
  const { setMode } = usePageMode();

  // Right-click context menu (#342): viewport coords so it doesn't drift when
  // the tab strip scrolls. Null = closed.
  const [menu, setMenu] = useState<{ x: number; y: number; tabId: string } | null>(null);
  // A close (single or mass) awaiting confirmation because it would discard unsaved work.
  const [pendingClose, setPendingClose] = useState<{ ids: string[]; victims: OpenPipeline[] } | null>(null);

  // Gate a close request on unsaved work: confirm if any target tab is unsaved,
  // else close atomically. Every close gesture goes through it: the menu, and
  // since CORE-281 the single × and the middle click too, so none loses work
  // without asking (a synced shared draft loses nothing, ADR-0088).
  const requestClose = useCallback(
    (ids: string[]) => {
      const victims = openTabs.filter((t) => ids.includes(t.id));
      if (victims.some(hasUnsavedWork)) {
        setPendingClose({ ids, victims });
      } else {
        closeTabs(ids);
      }
    },
    [openTabs, closeTabs],
  );

  const anyDirty = openTabs.some((t) => t.dirty);
  // ADR-0085: a Run tab in « pilotage » (or archived) has nothing to save, so no
  // Save is shown; in « Edit for this run » Save writes the Run's snapshot only.
  const activeTab = openTabs.find((t) => t.id === activeTabId);
  const activeLocked = isTabLocked(activeTab);
  // Validate and the indicator belong to a Pipeline's own tab — never a Run's
  // (its snapshot is not what the launch forms offer), and only once the
  // Pipeline is in the list (saved at least once under this id).
  const activeEntry =
    activeTab && activeTab.runId == null && activeTab.version == null
      ? pipelines.find((p) => p.id === activeTab.id)
      : undefined;
  // ADR-0088: a shared draft is saved as a version, through the « Save… » window.
  const activeDraft = activeTab?.draft != null;
  const saveVersionTab = saveVersionFor ? openTabs.find((t) => t.id === saveVersionFor) : undefined;
  const activeValidation = validationOf(activeEntry);
  const activeLastSaved = activeTabId ? lastSavedAt[activeTabId] : undefined;

  // The active tab stays in view: a Run, a pipeline or a mounted page.
  useActiveTabInView(listRef, activePage != null ? `page:${activePage}` : activeTabId);

  // The app's Runs leave the sessions out: they are read while a tab shows one.
  const sessionOpen = openTabs.some((tab) => tab.runId != null && isSessionPipeline(tab.pipeline));
  const runsById = useTabRuns(openTabs, useListedSessions(runs, sessionOpen ? "shown" : SESSIONS_HIDDEN));

  if (openTabs.length === 0 && pageTabCount === 0) return null;

  return (
    <>
    <div className="sh-tabs" data-testid="tab-bar">
      <div
        ref={listRef}
        className="sh-tabs__list"
        role="tablist"
        aria-label="Open documents"
        data-testid="tab-list"
        onWheel={(e) => {
          // A wheel over the strip scrolls it sideways.
          if (listRef.current && e.deltaY) listRef.current.scrollLeft += e.deltaY;
        }}
      >
        {openTabs.map((tab, index) => {
          const isActive = tab.id === activeTabId && activePage == null;
          const run = tab.runId != null ? runsById.get(tab.runId) : undefined;
          return (
            <DocTab
              key={tab.id}
              active={isActive}
              dirty={tab.dirty}
              external={tab.externalDirty}
              title={tabTitle(tab, run)}
              closeLabel={`Close ${tabTitle(tab, run)}`}
              kind={<TabKind tab={tab} run={run} />}
              label={<TabLabel tab={tab} run={run} />}
              labelTestId={`tab-title-${tab.id}`}
              drag={drag.props("doc", tab.id, index)}
              onActivate={() => {
                showPage(null);
                setActiveTab(tab.id);
              }}
              onClose={() => requestClose([tab.id])}
              onContextMenu={(e) => {
                e.preventDefault();
                setMenu({ x: e.clientX, y: e.clientY, tabId: tab.id });
              }}
            />
          );
        })}
        <PageTabButtons drag={drag} />
      </div>
      {overflowing && <OpenTabsMenu tabs={openTabs} runsById={runsById} />}
      <span className="sh-tabs__fill" />

      <div className="sh-tabs__actions">
        {activePage != null ? (
          <PageTabActions name={activePage} />
        ) : (
          <>
            {/* Unsaved changes make « Saved … ago » stale: the line under the tabs says them. */}
            {activeLastSaved != null && activeLastSaved > 0 && !activeTab?.dirty && (
              <span className="sh-tabs__saved" data-testid="saved-ago">
                Saved <RelativeDate at={activeLastSaved} form="long" />
              </span>
            )}
            {activeEntry && (
              <>
                <ValidationIndicator
                  validation={activeValidation}
                  projects={projects}
                  testId="toolbar-validation-indicator"
                />
                <Tooltip label="Validate" description="Projects this pipeline is offered to">
                  <Button
                    size="sm"
                    icon={BadgeCheck}
                    onClick={() => setValidateOpen(true)}
                    data-testid="validate-button"
                  >
                    Validate
                  </Button>
                </Tooltip>
              </>
            )}
            {activeTab?.runId != null && !activeLocked ? (
              <RunSaveGroup tab={{ ...activeTab, runId: activeTab.runId }} />
            ) : activeLocked || activeTab == null ? null : (
              <Tooltip label={activeDraft ? "Save…" : "Save"} kbd="Ctrl+S">
                <Button
                  size="sm"
                  tone="primary"
                  icon={Save}
                  onClick={() => {
                    if (activeTabId) void saving.run(async () => requestSave(activeTabId)).catch(() => {});
                  }}
                  disabled={!saving.pending && (activeDraft ? !activeTab?.dirty : !anyDirty)}
                  pending={saving.pending && "Saving…"}
                  data-testid="save-button"
                >
                  {activeDraft ? "Save…" : "Save"}
                </Button>
              </Tooltip>
            )}
            {activeTab?.runId != null && activeTab.runId === selectedRunId && (
              <IconButton
                icon={MessagesSquare}
                label="Chat view"
                description="The conversation with the agent"
                onClick={() => setMode("chat")}
                data-testid="run-chat-mode"
              />
            )}
          </>
        )}
      </div>
    </div>

      {menu && (
        <TabContextMenu
          x={menu.x}
          y={menu.y}
          tabId={menu.tabId}
          openTabs={openTabs}
          onDismiss={() => setMenu(null)}
          onSelect={(ids) => {
            // Close the menu BEFORE the confirm modal opens: both are z-50, so
            // leaving the menu up would let it sit over the modal.
            setMenu(null);
            requestClose(ids);
          }}
        />
      )}

      {activeEntry && (
        <ValidatePipelineModal
          open={validateOpen}
          pipelineId={activeEntry.id}
          pipelineName={activeEntry.name}
          validation={activeValidation}
          projects={projects}
          onClose={() => setValidateOpen(false)}
          onSaved={() => {
            void loadPipelines();
          }}
        />
      )}

      {saveVersionTab && (
        <SaveVersionModal
          key={saveVersionTab.id}
          pipelineName={saveVersionTab.pipeline.name}
          last={lastVersionOf(pipelines, saveVersionTab.id)}
          onClose={closeSaveVersion}
          onSave={async (saveAs) => {
            const result = await save(saveVersionTab.id, saveAs);
            closeSaveVersion();
            return result;
          }}
        />
      )}

      <ConfirmCloseTabsModal
        open={pendingClose != null}
        tabs={pendingClose?.victims ?? []}
        onCancel={() => setPendingClose(null)}
        onConfirm={() => {
          if (pendingClose) closeTabs(pendingClose.ids);
          setPendingClose(null);
        }}
      />
    </>
  );
}
