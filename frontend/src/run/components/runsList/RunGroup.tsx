import { useRef, type ReactNode } from "react";
import { Archive } from "lucide-react";
import type { ProjectGroup } from "../../../lib/groupByRepo";
import { BulkButton } from "../../../pipeline/components/BulkActionBar";
import GroupHeader from "../../../shared/ui/leftList/GroupHeader";
import { flattenAll, flattenVisible, type RunTreeNode } from "../../model/runTree";
import type { ProjectArchive } from "../../model/archiveRoots";
import { batchLabel, useArchiveBatch, type BatchProgress } from "../../store/runsList/archivingRuns";
import { useLeavingFocus } from "../../store/runsList/useLeavingRowFocus";
import { groupBatch, type RunsPaneState } from "../../store/runsList/useRunsPane";

/**
 * « Archive N completed runs » (CORE-775), on hover of a group's header; while
 * its batch is under way, a spinner and « 2/6 », hover or not. A click never
 * folds the group.
 */
function ArchiveGroupButton({
  archive,
  progress,
  onArchive,
}: {
  archive?: ProjectArchive;
  progress?: BatchProgress;
  onArchive: (byKeyboard: boolean) => void;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  const byKeyboard = useRef(false);
  // Gone with the focus on it: a keyboard goes on from the header.
  useLeavingFocus(ref, () => (byKeyboard.current ? (ref.current?.closest<HTMLElement>(".lp-group") ?? null) : null));
  const what = `completed run${archive?.count === 1 ? "" : "s"}`;
  return (
    <span ref={ref} className={progress ? undefined : "lp-hover-in"} onClick={(e) => e.stopPropagation()}>
      <BulkButton
        action={{
          key: "archive-group",
          icon: <Archive size={14} strokeWidth={1.5} aria-hidden />,
          // A click made with Enter or Space has no pointer: its detail is 0.
          onClick: (e) => {
            byKeyboard.current = e.detail === 0;
            onArchive(byKeyboard.current);
          },
          ...(progress
            ? { label: batchLabel(progress), progress }
            : archive?.refused
              ? { label: `Archive ${what}`, disabledReason: archive.refused }
              : { label: `Archive ${archive?.count} ${what}`, count: archive?.count, description: archive?.note }),
        }}
      />
    </span>
  );
}

/** A Projet group of the Runs list: its header, then the rows of its Runs unless it is folded. */
export default function RunGroup({
  group,
  pane,
  rows,
}: {
  group: ProjectGroup<RunTreeNode>;
  pane: RunsPaneState;
  rows: (nodes: RunTreeNode[]) => ReactNode;
}) {
  const {
    isGroupCollapsed, toggleGroup, isExpanded, archivingIds, runSel, selectGroup, groupArchives, archiveGroup,
    openProjectSettings, canOpenProjectSettings,
  } = pane;
  const section = useRef<HTMLElement>(null);
  useLeavingFocus(section);
  const progress = useArchiveBatch(groupBatch(group.key));
  const archive = groupArchives.get(group.key);
  const collapsed = isGroupCollapsed(group.key);
  const groupRuns = flattenAll(group.items);
  const visible = flattenVisible(group.items, isExpanded);
  // A row waiting on its archive cannot be ticked.
  const tickable = visible.map((n) => n.run.run_id).filter((id) => !archivingIds.has(id));
  const awaiting = groupRuns.filter((r) => r.status === "awaiting_user").length;
  return (
    <section
      ref={section}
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
        allSelected={tickable.length > 0 && tickable.every((id) => runSel.has(id))}
        onSelectAll={() => selectGroup("runs", tickable)}
        action={
          (archive || progress) && (
            <ArchiveGroupButton
              archive={archive}
              progress={progress}
              onArchive={(byKeyboard) => archiveGroup(group.key, byKeyboard)}
            />
          )
        }
        // #552 — the pencil: Settings › Projects on this group (CORE-96).
        onEdit={!group.deleted && canOpenProjectSettings ? () => openProjectSettings(group) : undefined}
        editLabel={group.kind === "project" ? "Edit project" : "Name project"}
        testPrefix="run-group"
        labelTestId="run-repo-label"
      />
      {!collapsed && rows(visible)}
    </section>
  );
}
