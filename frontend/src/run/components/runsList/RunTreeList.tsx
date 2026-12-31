import { useEffect } from "react";
import { Funnel, Loader2, Play, Plus } from "lucide-react";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { TriggerListEntry } from "../../../shared/generated/TriggerListEntry";
import { handleSelectionKeydown } from "../../../lib/selectionKeys";
import { flattenAll, flattenVisible, type RunTreeNode } from "../../model/runTree";
import GroupHeader from "../../../shared/ui/leftList/GroupHeader";
import ListEmpty from "../../../shared/ui/leftList/ListEmpty";
import ProjectArchive from "../../../proto771/ProjectArchive";
import { useProposal } from "../../../proto771/mode";
import { useArchive } from "../../../proto771/archive";
import RunRow from "./RunRow";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";
import type { ArchivedRuns } from "../../store/runsList/useArchivedRuns";
import ExtensionDecorations from "../../../shared/extensions/ExtensionDecorations";
import type { DecorationContext } from "../../../shared/extensions/contract";
import { whyNoRunAnywhere } from "../../model/runCreationRights";
import { incompleteCountLabel } from "../../model/archiveIncomplete";
import { useRunCreationRightsStore } from "../../store/runCreationRightsStore";

/** How close to the bottom the next page of archived Runs is asked for. */
const NEAR_BOTTOM_PX = 120;

/** The foot of the open section Archived: loading, or how many of how many. */
function ArchivedFoot({ archived, shown, total }: { archived: ArchivedRuns; shown: number; total: number }) {
  if (archived.failed) {
    return (
      <div className="lp-more-row" data-testid="run-archived-failed" role="status">
        Archived runs could not be loaded
      </div>
    );
  }
  if (archived.loading || archived.loadingMore) {
    return (
      <div className="lp-more-row" data-testid="run-archived-loading" role="status">
        <Loader2 size={12} strokeWidth={1.5} className="animate-spin" aria-hidden />
        Loading archived runs…
      </div>
    );
  }
  if (!archived.hasMore) return null;
  return (
    <div className="lp-more-row" data-testid="run-archived-more">
      {shown} of {total} · scroll for more
    </div>
  );
}

/** The empty Runs list is about no entity (`runs/empty`). */
const RUNS_EMPTY: Omit<DecorationContext, "location" | "run" | "project"> = { entity: null };

interface Props {
  pane: RunsPaneState;
  runs: RunListEntry[];
  triggers: TriggerListEntry[];
  selectedRunId: string | null;
  onSelectRun: (runId: string) => void;
  onSelectTrigger?: (triggerId: string) => void;
  onShowTriggers: () => void;
  /** The empty list's one action. */
  onNewRun: () => void;
}

/**
 * The scrollable run tree: the flat or Projet-grouped active list, then the
 * collapsible Archived section. Each group draws a hairline under every row
 * but its last.
 */
export default function RunTreeList({
  pane,
  runs,
  triggers,
  selectedRunId,
  onSelectRun,
  onSelectTrigger,
  onShowTriggers,
  onNewRun,
}: Props) {
  const {
    runsScrollRef, visibleRunIds, runSelIds, selectVisible, clearSel, cleanupItems, setRunBulkKind,
    filterActive, clearFilters, runGroups, activeTree, isExpanded, runSel, selectGroup,
    openProjectSettings, canOpenProjectSettings, archivedCount, archivedIncomplete, archivedOpen, setArchivedOpen, archivedTree,
    isGroupCollapsed, toggleGroup, archived, searching, clearFilterAndSearch,
  } = pane;
  const proposal = useProposal();
  const show = useArchive((s) => s.show);
  useEffect(() => {
    if (show === 0) return;
    setArchivedOpen(true);
    const t = setTimeout(() => {
      const list = runsScrollRef.current;
      const section = list?.querySelector<HTMLElement>('[data-testid="run-archived-section"]');
      if (list && section) list.scrollTo({ top: section.offsetTop, behavior: "smooth" });
    }, 120);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [show]);
  const archivedVisible = archivedOpen ? flattenVisible(archivedTree, isExpanded) : [];
  // A page whose rows do not fill the pane (folded children, a short list)
  // leaves nothing to scroll: the next one is asked at once.
  const { hasMore, loadMore } = archived;
  useEffect(() => {
    const el = runsScrollRef.current;
    if (hasMore && el && el.scrollHeight - el.clientHeight <= NEAR_BOTTOM_PX && el.clientHeight > 0) loadMore();
  }, [hasMore, loadMore, archivedVisible.length, runsScrollRef]);
  // CORE-5, CORE-205: New run greyed, with why, where no Projet allows creating a Run.
  const noRunReason = useRunCreationRightsStore((s) => whyNoRunAnywhere(s.rights));
  const renderRunRow = (node: RunTreeNode) => (
    <RunRow
      key={node.run.run_id}
      node={node}
      pane={pane}
      selectedRunId={selectedRunId}
      triggers={triggers}
      onSelectRun={onSelectRun}
      onSelectTrigger={onSelectTrigger}
      onShowTriggers={onShowTriggers}
    />
  );

  const rows = (nodes: RunTreeNode[]) => <div className="lp-rows">{nodes.map(renderRunRow)}</div>;

  return (
    <div
      ref={runsScrollRef}
      className="lp-scroll"
      tabIndex={-1}
      // CORE-377: the bottom of the list asks for the next page of archived Runs.
      onScroll={(e) => {
        const el = e.currentTarget;
        if (el.scrollTop + el.clientHeight >= el.scrollHeight - NEAR_BOTTOM_PX) archived.loadMore();
      }}
      onKeyDown={(e) =>
        handleSelectionKeydown(e, {
          tab: "runs",
          visibleIds: visibleRunIds,
          hasSelection: runSelIds.length > 0,
          selectVisible,
          clear: clearSel,
          onBulkDelete: () => {
            if (proposal) return pane.archiveSelection();
            if (cleanupItems.length > 0) setRunBulkKind("cleanup");
          },
        })
      }
    >
      {runs.length === 0 && archivedCount === 0 && !filterActive && !searching && (
        <ListEmpty
          icon={Play}
          title="No runs"
          actionLabel="New run"
          actionIcon={Plus}
          onAction={onNewRun}
          actionRefused={noRunReason}
          testId="runs-empty"
        >
          {/* API 0.11: what the extensions say about the empty list; nothing
              at all without a contribution. */}
          <ExtensionDecorations<DecorationContext>
            location="runs/empty"
            extra={RUNS_EMPTY}
            block
            className="flex-col items-center px-3"
          />
        </ListEmpty>
      )}
      {(filterActive || searching) && activeTree.length === 0 && archivedCount === 0 && (
        <ListEmpty
          icon={Funnel}
          title="No match"
          actionLabel={searching ? "Clear filter and search" : "Clear filters"}
          onAction={searching ? clearFilterAndSearch : clearFilters}
          testId="run-filter-empty"
        />
      )}
      {runGroups === null
        ? rows(flattenVisible(activeTree, isExpanded))
        : runGroups.map((group) => {
            const collapsed = isGroupCollapsed(group.key);
            const groupRuns = flattenAll(group.items);
            const visible = flattenVisible(group.items, isExpanded);
            const awaiting = groupRuns.filter((r) => r.status === "awaiting_user").length;
            return (
              <section
                key={group.key}
                className="lp-section"
                data-testid="run-repo-group"
                data-project={group.kind === "project" ? "true" : "false"}
                data-collapsed={collapsed ? "true" : "false"}
              >
                <GroupHeader
                  label={group.label}
                  title={group.title}
                  count={groupRuns.length}
                  deleted={group.deleted}
                  collapsed={collapsed}
                  onToggle={() => toggleGroup(group.key)}
                  awaiting={awaiting}
                  // #577 — "select all in this Projet" (on header hover).
                  allSelected={visible.length > 0 && visible.every((n) => runSel.has(n.run.run_id))}
                  onSelectAll={() => selectGroup("runs", visible.map((n) => n.run.run_id))}
                  // #552 — the pencil: Settings › Projects on this group (CORE-96).
                  onEdit={!group.deleted && canOpenProjectSettings ? () => openProjectSettings(group) : undefined}
                  editLabel={group.kind === "project" ? "Edit project" : "Name project"}
                  action={proposal ? <ProjectArchive groupKey={group.key} nodes={group.items} matches={pane.matchRun} /> : undefined}
                  testPrefix="run-group"
                  labelTestId="run-repo-label"
                />
                {!collapsed && rows(visible)}
              </section>
            );
          })}
      {/* #136 — archived runs in their own collapsible section below the
          active list, rendered as a tree like the active one. The rendered
          gate is `archivedOpen` ALONE — never `archivedOpen || some(selected)`,
          which dead-locks the toggle while a selected run is archived
          (see decision 4). */}
      {archivedCount > 0 && (
        <section className="lp-section" data-testid="run-archived-section">
          <GroupHeader
            label="Archived"
            count={archivedCount}
            incomplete={{ count: archivedIncomplete, label: incompleteCountLabel(archivedIncomplete) }}
            collapsed={!archivedOpen}
            onToggle={() => setArchivedOpen((o) => !o)}
            allSelected={
              archivedVisible.length > 0 && archivedVisible.every((n) => runSel.has(n.run.run_id))
            }
            onSelectAll={() => selectGroup("runs", archivedVisible.map((n) => n.run.run_id))}
            testPrefix="run-archived"
            labelTestId="run-archived-label"
          />
          {archivedOpen && rows(archivedVisible)}
          {archivedOpen && <ArchivedFoot archived={archived} shown={archived.runs.length} total={archivedCount} />}
        </section>
      )}
    </div>
  );
}
