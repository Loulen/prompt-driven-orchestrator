import { useMemo, type CSSProperties } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { waitingForStartedNodesLabel } from "../../model/nodePlay";
import type { TriggerListEntry } from "../../../shared/generated/TriggerListEntry";
import type { RunTreeNode } from "../../model/runTree";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";
import ExtensionDecorations from "../../../shared/extensions/ExtensionDecorations";
import type { DecorationContext } from "../../../shared/extensions/contract";
import HoverBar from "../../../shared/ui/leftList/HoverBar";
import { keepRowKeys } from "../../../shared/ui/leftList/rowKeys";
import RunRowAction, { IncompleteMark } from "./RunRowAction";
import RunRowMenu, { type RunRowMenuPane } from "./RunRowMenu";
import RunParentLink, { type RunParentLinkPane } from "./RunParentLink";
import RunRowPeople from "./RunRowPeople";
import { ChildPills, ExternalSourceChip, Highlighted, NodePips, RunFigures, RunRowLead, RunStatusMark, SetAsideMark, TriggerMark } from "./RunRowParts";
import { searchRun } from "../../model/runListSearch";
import { shownNodes } from "../../model/runRowNodes";
import type { RunGesture } from "../../model/runGestures";
import { hasSecondLine, isSecondLineElement, RUN_ROW, RUN_ROW_LOCATIONS } from "../../model/runRowElements";
import { useAppearancePreview, useElementMarks, useElementShown } from "../../../hooks/useElementMarks";
import { useHideableContributions } from "../../../shared/extensions/hideableContributions";
import { useRowArchiving } from "../../store/runsList/archivingRuns";
import { useLeavingRowFocus } from "../../store/runsList/useLeavingRowFocus";
import { liveChildrenReason } from "../../model/archiveRoots";
import { rowStatus } from "../../model/runStatusWord";
import { armTerminalFocusOnMouse } from "../../../session/model/terminalFocusIntent";

/** What a row reads of the Runs tab's state. */
export type RunRowPane = Pick<
  RunsPaneState,
  | "isExpanded"
  | "setExpanded"
  | "runSel"
  | "renamingRunId"
  | "renameValue"
  | "setRenameValue"
  | "renameInputRef"
  | "commitRename"
  | "cancelRename"
  | "startRename"
  | "handlePause"
  | "handleResume"
  | "handleArchive"
  | "setConfirmForget"
  | "runsScrollRef"
  | "selectRange"
  | "toggleSel"
  | "visibleRunIds"
  | "runById"
  | "whyNotOnRow"
> & Partial<Pick<RunsPaneState, "search" | "searching">> &
  RunParentLinkPane &
  RunRowMenuPane;

interface Props {
  node: RunTreeNode;
  pane: RunRowPane;
  selectedRunId: string | null;
  triggers: TriggerListEntry[];
  onSelectRun: (runId: string) => void;
  onSelectTrigger?: (triggerId: string) => void;
  /** Switch the left panel to its Triggers tab (the trigger mark's target). */
  onShowTriggers: () => void;
  /** A sample Run's own cost, in a preview of Settings › Appearance. */
  sampleCost?: number;
}

/**
 * One Run of the Runs list, on two lines (#258, #783): its status
 * (the select control too), its name, its Trigger, its child counts and its
 * nodes' progress; then its pipeline, the extensions' marks and people, its
 * last activity (a Date relative) and its cost. While its archive is under
 * way it waits: dimmed, a spinner for its status, « archiving » for its date.
 * Indented 12 px per level of the tree, which
 * `model/runTree.ts` computes; this only renders. The hover bar holds the one
 * action its status calls for and the « ⋯ » menu.
 *
 * Every element but its status and its name is an Élément masquable
 * (`model/runRowElements.ts`): one the Apparence hides is not rendered, and the
 * row takes one line when its whole second line is hidden — the Apparence
 * decides, not the Run, so every row of the list keeps one height. In a preview
 * of Settings › Appearance, pointing to an element of a hidden second line
 * brings that line back as a ghost (`data-ghost-line`), the row still counting
 * one line (`data-lines="1"`). A preview's row is inert too: no hover bar, out
 * of the tab order.
 */
export default function RunRow({
  node,
  pane,
  selectedRunId,
  triggers,
  onSelectRun,
  onSelectTrigger,
  onShowTriggers,
  sampleCost,
}: Props) {
  const {
    isExpanded, setExpanded, runSel, renamingRunId, renameValue, setRenameValue, renameInputRef,
    commitRename, cancelRename, startRename, handlePause, handleResume, handleArchive,
    setConfirmForget, runsScrollRef, selectRange, toggleSel, visibleRunIds, runById, whyNotOnRow,
  } = pane;
  const run = node.run;
  const preview = useAppearancePreview();
  const marksOf = useElementMarks();
  const contributions = useHideableContributions("runs.list", RUN_ROW_LOCATIONS);
  // From what the Apparence shows alone: a preview's ghost never keeps a line.
  const shown = useElementShown();
  const contributionIds = contributions.map((c) => c.id);
  const secondLine = hasSecondLine(shown, contributionIds);
  // A root whose parent sits in the other section (active / archived) links to it.
  const linkedParent = node.sectionParentLink ? runById.get(node.sectionParentLink) : undefined;
  // A preview points to an element of a hidden second line that this row can
  // draw: the line comes back as a ghost, to show that element at its place;
  // the row still counts one line.
  const pointed = preview?.pointed ?? null;
  const ghostLine =
    !secondLine &&
    pointed !== null &&
    isSecondLineElement(pointed, contributionIds) &&
    (pointed !== RUN_ROW.parent || linkedParent !== undefined) &&
    !(preview?.sample && contributionIds.includes(pointed));
  const triggerMarks = marksOf(RUN_ROW.trigger);
  const sourceMarks = marksOf(RUN_ROW.externalSource);
  const pillsMarks = marksOf(RUN_ROW.childPills);
  const pipsMarks = marksOf(RUN_ROW.nodePips);
  const pipelineMarks = marksOf(RUN_ROW.pipeline);
  const parentMarks = marksOf(RUN_ROW.parent);
  // ADR-0081 (#31): what the `run/item` decorations mark.
  const decorated = useMemo(
    () => ({
      entity: {
        kind: "run",
        id: run.run_id,
        attributes: run.attributes ?? {},
        ...(run.name ? { name: run.name } : {}),
      },
    }),
    [run.run_id, run.attributes, run.name],
  );
  const hasChildren = node.children.length > 0;
  const expanded = hasChildren && isExpanded(run.run_id);
  const isOpen = run.run_id === selectedRunId;
  const rowSelected = runSel.has(run.run_id);
  const isArchived = run.status === "archived";
  const archiving = useRowArchiving(run.run_id, isArchived); // CORE-378
  const rowRef = useLeavingRowFocus(run.run_id); // CORE-773
  const incomplete = isArchived ? run.archive_incomplete : undefined; // CORE-586
  // CORE-42: each gesture also needs the caller's right to make it;
  // CORE-205: a refused one stays, greyed, with the refusal's sentence.
  const whyNot = (gesture: RunGesture) => whyNotOnRow(run.run_id, gesture);
  const refused = {
    cleanup: whyNot("cleanup_run"),
    rename: whyNot("rename_run"),
    forget: whyNot("delete"),
    pause: whyNot("pause_run"),
    resume: whyNot("resume_run"),
    retryAll: whyNot("retry_all"),
  };
  const canForget = isArchived;
  const isRenaming = renamingRunId === run.run_id;
  const label = run.name || run.run_id.slice(0, 20);
  const hits = pane.searching ? searchRun(run, pane.search ?? "") : null; // CORE-377
  // #110 — gate on EXPLICIT statuses, never isLiveRun/isTerminalRun: the former
  // includes `paused` (would wrongly show Pause on a paused run → 409); the
  // latter includes `archived` (would wrongly show Retry-all on archived → 409).
  // Each set is a subset of its daemon guard's accepted statuses.
  const canPause = run.status === "running" || run.status === "awaiting_user";
  const canResume = run.status === "paused";
  const finished =
    run.status === "completed" ||
    run.status === "failed" ||
    run.status === "halted" ||
    run.status === "skipped";
  // CORE-773: the daemon refuses a Run whose child is live. Counted on the whole
  // tree, a filtered child included. « Stop and archive » says it in its dialog.
  const archiveRefused =
    refused.cleanup ?? (finished ? liveChildrenReason(node.counts.running + node.counts.stale) : undefined);
  // A stalled run (#180) shows its own steady mark, an archived one the status
  // it ended on (CORE-377). `stalled` is derived per read by the daemon.
  const mark = rowStatus(run);
  // #503: the mark carries the failure reason; #588: the awaiting reason.
  const reason =
    run.failure_reason ??
    run.awaiting_reason ??
    (run.waiting_for_started_nodes
      ? `Reached End, ${waitingForStartedNodesLabel(run.waiting_for_started_nodes)}`
      : undefined);
  const trigger = run.triggered_by
    ? (triggers.find((t) => t.id === run.triggered_by)?.name ?? run.triggered_by)
    : null;

  return (
    <div
      ref={rowRef}
      role="button"
      tabIndex={preview ? -1 : 0}
      className="lp-row"
      data-run-row={run.run_id}
      data-lines={secondLine ? 2 : 1}
      data-ghost-line={ghostLine || undefined}
      data-depth={node.depth}
      data-open={isOpen || undefined}
      data-checked={rowSelected || undefined}
      data-archived={isArchived || undefined}
      data-archiving={archiving || undefined}
      data-incomplete={incomplete ? true : undefined}
      aria-busy={archiving || undefined}
      // Its name and its status: the rest of the row has its own names.
      aria-label={`${label}, ${mark.word}`}
      aria-current={isOpen || undefined}
      aria-level={node.depth + 1}
      aria-expanded={hasChildren ? expanded : undefined}
      style={{ "--depth": node.depth } as CSSProperties}
      onClick={(e) => {
        // CORE-494: a Run opened with the mouse focuses the terminal it shows.
        armTerminalFocusOnMouse(e);
        onSelectRun(run.run_id);
      }}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelectRun(run.run_id);
        } else if (e.key === "F2" && !refused.rename) {
          e.preventDefault();
          startRename(run);
        } else if (e.key === "ArrowRight" && hasChildren && !expanded) {
          // #783 decision 2 — ← / → drive the tree from the focused row: → opens
          // a collapsed parent; ← closes an open one, or climbs to the parent
          // row when there is nothing left to close.
          e.preventDefault();
          setExpanded(run.run_id, true);
        } else if (e.key === "ArrowLeft") {
          if (hasChildren && expanded) {
            e.preventDefault();
            setExpanded(run.run_id, false);
          } else if (run.parent_run_id) {
            e.preventDefault();
            runsScrollRef.current
              ?.querySelector<HTMLElement>(`[data-run-row="${run.parent_run_id}"]`)
              ?.focus();
          }
        }
      }}
    >
      <span className="lp-lead">
        {hasChildren ? (
          <button
            type="button"
            className="lp-chev"
            aria-label={expanded ? "Collapse child runs" : "Expand child runs"}
            title={expanded ? "Collapse child runs" : "Expand child runs"}
            aria-expanded={expanded}
            data-testid="run-tree-chevron"
            onClick={(e) => {
              e.stopPropagation();
              setExpanded(run.run_id, !expanded);
            }}
            onKeyDown={keepRowKeys}
          >
            {expanded ? <ChevronDown size={14} strokeWidth={1.5} /> : <ChevronRight size={14} strokeWidth={1.5} />}
          </button>
        ) : (
          <span className="lp-chev lp-chev--none" />
        )}
        {/* #577 — the status mark doubles as the select control. */}
        <RunStatusMark
          status={mark.status}
          word={mark.word}
          reason={reason}
          name={label}
          selected={rowSelected}
          selecting={runSel.size > 0}
          archiving={archiving}
          onSelect={(e) => {
            if (e.shiftKey) selectRange("runs", run.run_id, visibleRunIds);
            else toggleSel("runs", run.run_id);
          }}
        />
      </span>
      <span className="lp-l1">
        {isRenaming ? (
          <input
            ref={renameInputRef}
            className="lp-rename"
            aria-label="Name"
            value={renameValue}
            onChange={(e) => setRenameValue(e.target.value)}
            onBlur={() => commitRename()}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") commitRename();
              if (e.key === "Escape") cancelRename();
            }}
            onClick={(e) => e.stopPropagation()}
            data-testid="rename-input"
          />
        ) : (
          <span className="lp-name" title={run.name || run.run_id} data-testid="run-display-label">
            <Highlighted text={label} hits={hits?.name} />
          </span>
        )}
        {incomplete && <IncompleteMark incomplete={incomplete} />}
        {run.provenance && sourceMarks && <ExternalSourceChip source={run.provenance} marks={sourceMarks} />}
        {trigger !== null && triggerMarks && (
          <TriggerMark
            name={trigger}
            marks={triggerMarks}
            onOpen={() => {
              if (run.triggered_by) onSelectTrigger?.(run.triggered_by);
              onShowTriggers();
            }}
          />
        )}
        {hasChildren && pillsMarks && (
          <ChildPills
            counts={node.counts}
            marks={pillsMarks}
            // Decision 1 — the pills of a COLLAPSED parent expand it; once open
            // they are inert and the click reaches the row as usual.
            onExpand={expanded ? undefined : () => setExpanded(run.run_id, true)}
          />
        )}
        <span className="lp-end">
          {pipsMarks && <NodePips nodes={shownNodes(run)} marks={pipsMarks} />}
        </span>
      </span>
      {(secondLine || ghostLine) && (
        <span className="lp-l2">
          {pipelineMarks && <RunRowLead run={run} hits={hits?.pipeline} marks={pipelineMarks} />}
          {linkedParent && parentMarks && (
            <RunParentLink parent={linkedParent} pane={pane} onSelectRun={onSelectRun} marks={parentMarks} />
          )}
          <span className="lp-end">
            {/* The extensions' marks (`run/item`, ADR-0081) and people
                (`run/item/people`, API 0.12), before the figures; nothing at all
                without a contribution, or with every one hidden. */}
            <span className="lp-deco">
              <SetAsideMark run={run} />
              <ExtensionDecorations<DecorationContext> location="run/item" extra={decorated} nowrap />
              <RunRowPeople run={run} />
            </span>
            <RunFigures
              run={run}
              duration={marksOf(RUN_ROW.duration)}
              cost={marksOf(RUN_ROW.cost)}
              sampleCost={sampleCost}
              archiving={archiving}
            />
          </span>
        </span>
      )}
      {!isRenaming && !preview && (
        <HoverBar testId="run-row-actions">
          <RunRowAction
            runId={run.run_id}
            incomplete={incomplete}
            canPause={canPause}
            canResume={canResume}
            canArchive={finished}
            archiving={archiving}
            archiveRefused={archiveRefused}
            canForget={canForget}
            refused={refused}
            onPause={() => handlePause(run.run_id)}
            onResume={() => handleResume(run.run_id)}
            onArchive={(byKeyboard) => void handleArchive(run.run_id, { byKeyboard })}
            onForget={() => setConfirmForget(run.run_id)}
          />
          <RunRowMenu
            run={run}
            pane={pane}
            isRenaming={isRenaming}
            canPause={canPause}
            canResume={canResume}
            canRetryAll={finished}
            canCleanup={!isArchived}
            archiving={archiving}
            archiveRefused={archiveRefused}
            canForget={canForget}
            refused={refused}
          />
        </HoverBar>
      )}
    </div>
  );
}
