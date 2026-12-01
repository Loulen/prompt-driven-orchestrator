import {
  ArrowLeft,
  Bot,
  FilePlus,
  Info,
  Maximize,
  Play,
  Plus,
  Redo2,
  RotateCcw,
  SquareTerminal,
  StickyNote,
  Terminal,
  Undo2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { Button, IconButton, Tooltip } from "../../shared/ui/kit";
import { usePipelineLinkBack } from "../../shared/extensions/pipelineLinkReturn";
import { ReviewIcon } from "../../shared/ui/brand/AccentIcons";
import type { PendingTone } from "../../review/model/commentStatus";
import type { RunState } from "../../shared/generated/RunState";
import type { NodeType } from "../../shared/generated/NodeType";
import type { LibraryEntry } from "../model/library";
import LibrarySubmenu from "./LibrarySubmenu";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
} from "../../shared/ui/dropdown-menu";
import { useEditStore } from "../store/editStore";
import { useActiveDraft } from "../store/useDraftPresence";
import RunToolbarActions from "./RunToolbarActions";
import RunEditControl, { type RunEdit } from "./RunEditControl";
import RunSearchToggle from "../../run/components/runSearch/RunSearchToggle";

interface Props {
  onAddNode: (type: NodeType) => void;
  onAddNote: () => void;
  // #345: open the "Add node from YAML…" modal (paste/upload a node definition).
  onAddNodeFromYaml: () => void;
  libraryEntries: LibraryEntry[];
  /** CORE-248: why the caller may not read the library, `null` when it may. */
  libraryRefused?: string | null;
  onLibraryDelete: (name: string) => void;
  getDropPosition?: () => { x: number; y: number };
  // Lights `(i)` (and its `aria-pressed`). #938: on a template canvas the host
  // passes "open on a tab other than Assistant", never with `assistantActive`.
  infoOpen?: boolean;
  onToggleInfo?: () => void;
  // #302 / ADR-0048: the "agent" glyph beside `(i)`. Toggles the Pipeline info
  // panel on the Assistant tab (the library authoring copilot). Only
  // wired for a library *template* canvas (`assistantAvailable`) — on a run
  // canvas the same access path leads to the Manager tab instead.
  assistantAvailable?: boolean;
  assistantActive?: boolean;
  onOpenAssistant?: () => void;
  // #752 (CONTEXT.md « Accès rapide Review »): the Review quick access, in the
  // slot the "Run repositories" toggle used to hold (Repositories is a tab of the
  // Run panel now). A real link to the Run's Review page — same tab, like the
  // Diff tab's "Review page" button — with a pill = `pendingCount()` (sent, not
  // resolved). The colour carries the nuance, never the number: outlined blue
  // pending, solid blue ≥ 1 unread reply, amber ≥ 1 resolution proposed (wins).
  // Passed for every non-archived Run; absent on templates and archived Runs.
  reviewHref?: string;
  reviewPending?: number;
  reviewTone?: PendingTone;
  reviewTitle?: string;
  // #315: an archived run's canvas is read-only — hide every editing control
  // (the `+` menu with its Library and Script node, undo/redo). Only the
  // Pipeline-info button survives so the archived pipeline stays inspectable.
  // ADR-0085: a Run followed in « pilotage » is read-only the same way.
  readOnly?: boolean;
  // ADR-0085: the « Edit » control of a non-archived Run. Absent on a pipeline
  // tab (always editable) and on an archived Run (read-only for good).
  runEdit?: RunEdit;
  // #598 / ADR-0049: the "finished-run" action group — the three ways to
  // continue a TERMINAL, non-archived run, contextual to the run on screen.
  // Shown only when `finishedRun` is true (terminal ∧ !archived). Variant A
  // (icon cluster): Reopen (Play, accent — re-project & drive), Retry-all
  // (RotateCcw — archive & fresh run, gated by its confirm modal) and Open shell
  // (Terminal — a bash in the worktree). Absent on a live run, where these
  // actions have no meaning.
  finishedRun?: boolean;
  onReopen?: () => void;
  onRetryAll?: () => void;
  /** CORE-205: why the caller may not reopen the Run (the icon greyed), else absent. */
  reopenRefused?: string;
  /** CORE-205: why the caller may not retry it all (the icon greyed), else absent. */
  retryAllRefused?: string;
  onOpenShell?: () => void;
  // #30: the Run of a Run's canvas: the extensions' `run/toolbar` actions sit
  // after the finished-run group. Absent on a template's canvas.
  run?: RunState | null;
  /** The view group: fit the canvas, zoom in and out. */
  view?: { fit: () => void; zoomIn: () => void; zoomOut: () => void };
}

export default function EditToolbar({ onAddNode, onAddNote, onAddNodeFromYaml, libraryEntries, libraryRefused = null, onLibraryDelete, getDropPosition, infoOpen, onToggleInfo, assistantAvailable = false, assistantActive = false, onOpenAssistant, reviewHref, reviewPending = 0, reviewTone = "pending", reviewTitle = "Review", readOnly = false, finishedRun = false, onReopen, onRetryAll, reopenRefused, retryAllRefused, onOpenShell, run = null, runEdit, view }: Props) {
  // Read undo/redo straight from the store (ADR-0014 / #226): they have no
  // component-local dependency, unlike the prop-drilled add callbacks, so
  // the point-of-use selector idiom is the right fit. `canUndo`/`canRedo` are
  // derived (reactive) rather than stored — no duplicated state to keep in sync.
  const undo = useEditStore((s) => s.undo);
  const redo = useEditStore((s) => s.redo);
  // ADR-0088: a shared draft keeps the history of my own changes.
  const draft = useActiveDraft();
  const canUndo = useEditStore((s) => {
    const t = s.activeTabId;
    return t != null && (s.history[t]?.past.length ?? 0) > 0;
  }) || (draft?.canUndo ?? false);
  const canRedo = useEditStore((s) => {
    const t = s.activeTabId;
    return t != null && (s.history[t]?.future.length ?? 0) > 0;
  }) || (draft?.canRedo ?? false);
  // A group sits before the trailing controls: they open with a separator.
  const leadingGroup = !readOnly || runEdit != null || finishedRun;
  const sep = <span className="cv-tb__sep" aria-hidden />;

  const linkBack = usePipelineLinkBack();
  return (
    <div className="cv-tb" role="toolbar" aria-label="Canvas tools" data-testid="edit-toolbar">
      {/* MT-15: over a template a Pipeline link opened, the way back leads the bar. */}
      {linkBack && (
        <>
          <Button tone="ghost" size="sm" icon={ArrowLeft} onClick={linkBack.back} data-testid="pipeline-link-back">
            {linkBack.label}
          </Button>
          {sep}
        </>
      )}
      {/* ADR-0085: the « Edit » control of a Run leads the bar. */}
      {runEdit && (
        <>
          <RunEditControl runEdit={runEdit} />
          {!readOnly && sep}
        </>
      )}

      {/* #315: every editing affordance is suppressed on a read-only canvas. */}
      {!readOnly && (
        <>
          {/* #307: the `+` is a menu — create a Node, a Script node or a canvas
              Note, a node from YAML (#345), or take one from the Library.
              CORE-194: Script node and Library moved in from their own icons;
              the Library is a side submenu. No ForEach entry: a fan-out is a
              `collection` loop region (#151). No Merge entry (ADR-0082):
              convergence is drawn by wiring several edges into any node. */}
          <DropdownMenu>
            <Tooltip label="Add">
              <DropdownMenuTrigger data-testid="toolbar-add" className="d-icon" aria-label="Add">
                <Plus size={14} strokeWidth={1.5} aria-hidden />
              </DropdownMenuTrigger>
            </Tooltip>
            <DropdownMenuContent className="cv-menu" side="bottom" align="start">
              <DropdownMenuItem data-testid="add-menu-node" className="cv-menu__item" onClick={() => onAddNode("agent")}>
                <Bot size={14} strokeWidth={1.5} aria-hidden />
                <span>Node</span>
              </DropdownMenuItem>
              <DropdownMenuItem data-testid="add-menu-script" className="cv-menu__item" onClick={() => onAddNode("script")}>
                <SquareTerminal size={14} strokeWidth={1.5} aria-hidden />
                <span>Script node</span>
              </DropdownMenuItem>
              <DropdownMenuItem data-testid="add-menu-note" className="cv-menu__item" onClick={() => onAddNote()}>
                <StickyNote size={14} strokeWidth={1.5} aria-hidden />
                <span>Note</span>
              </DropdownMenuItem>
              {/* `FilePlus`, NOT `FileUp` (which belongs to the foreign-workflow import). */}
              <DropdownMenuItem
                data-testid="add-menu-node-from-yaml"
                className="cv-menu__item"
                onClick={() => onAddNodeFromYaml()}
              >
                <FilePlus size={14} strokeWidth={1.5} aria-hidden />
                <span>Node from YAML…</span>
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <LibrarySubmenu
                entries={libraryEntries}
                refused={libraryRefused}
                onDelete={onLibraryDelete}
                getDropPosition={getDropPosition}
              />
            </DropdownMenuContent>
          </DropdownMenu>

          {sep}

          <IconButton
            icon={Undo2}
            label={draft?.undoLabel ? `Undo ${draft.undoLabel}` : "Undo"}
            kbd="Ctrl+Z"
            data-testid="toolbar-undo"
            onClick={() => undo()}
            disabled={!canUndo}
          />
          <IconButton
            icon={Redo2}
            label={draft?.redoLabel ? `Redo ${draft.redoLabel}` : "Redo"}
            kbd="Ctrl+Y"
            data-testid="toolbar-redo"
            onClick={() => redo()}
            disabled={!canRedo}
          />
        </>
      )}

      {/* #598 / ADR-0049: the finished-run group — the three ways to continue
          a TERMINAL, non-archived run. */}
      {finishedRun && (
        <>
          {(!readOnly || runEdit) && sep}
          {onReopen && (
            <IconButton icon={Play} label="Reopen run" data-testid="toolbar-reopen" disabledReason={reopenRefused} onClick={onReopen} />
          )}
          {onRetryAll && (
            <IconButton
              icon={RotateCcw}
              label="Retry all"
              data-testid="toolbar-retry-all"
              disabledReason={retryAllRefused}
              onClick={onRetryAll}
            />
          )}
          {onOpenShell && (
            <IconButton icon={Terminal} label="Open shell in worktree" data-testid="toolbar-open-shell" onClick={onOpenShell} />
          )}
        </>
      )}

      {/* The view group: fit, zoom in, zoom out. */}
      {view && (
        <>
          {leadingGroup && sep}
          <IconButton icon={Maximize} label="Fit view" data-testid="toolbar-fit" onClick={view.fit} />
          <IconButton icon={ZoomIn} label="Zoom in" data-testid="toolbar-zoom-in" onClick={view.zoomIn} />
          <IconButton icon={ZoomOut} label="Zoom out" data-testid="toolbar-zoom-out" onClick={view.zoomOut} />
        </>
      )}

      {(reviewHref || run || onToggleInfo || (assistantAvailable && onOpenAssistant)) && sep}

      {/* The extensions' `run/toolbar` actions open the Review group, with no
          separator of their own (IIP-2). */}
      {run && <RunToolbarActions run={run} />}

      {/* #752: the Review quick access — navigation, not a toggle (no
          `aria-pressed`). The pill is the pending count; its tone is the nuance. */}
      {reviewHref && (
        <Tooltip label={reviewTitle}>
          <a
            href={reviewHref}
            data-testid="toolbar-review"
            aria-label={reviewTitle}
            data-pending={reviewPending > 0 ? reviewPending : undefined}
            data-tone={reviewPending > 0 ? reviewTone : undefined}
            className="d-icon"
          >
            <ReviewIcon size={14} />
            {reviewPending > 0 && (
              <span
                data-testid="toolbar-review-pill"
                aria-hidden
                className="cv-tb__badge"
                data-tone={reviewTone}
              >
                {reviewPending}
              </span>
            )}
          </a>
        </Tooltip>
      )}

      {/* The loupe: the search over the Run's transcripts. */}
      {run && <RunSearchToggle runId={run.run_id} />}

      {/* #302 / ADR-0048: the "agent" glyph, immediately left of `(i)`, both
          driving the same Pipeline info panel — the Bot toggles the Assistant
          tab. #938: the host lights at most one of the two. */}
      {assistantAvailable && onOpenAssistant && (
        <IconButton
          icon={Bot}
          label="Pipeline assistant"
          data-testid="toolbar-assistant"
          pressed={assistantActive}
          onClick={onOpenAssistant}
        />
      )}
      {onToggleInfo && (
        <IconButton
          icon={Info}
          label="Pipeline info"
          data-testid="toolbar-info"
          pressed={infoOpen ?? false}
          onClick={onToggleInfo}
        />
      )}
    </div>
  );
}
