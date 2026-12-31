import { useCallback, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { ChevronDown, Lock } from "lucide-react";
import { nodeStatusTone } from "../../../shared/ui/kit/statusMeta";
import { toneColor } from "../../../shared/ui/kit/tones";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import {
  ResizablePanelGroup,
  ResizablePanel,
  ResizableHandle,
} from "../../../shared/ui/resizable";
import { runLabel, terminalTitle } from "../../../session/model/terminalIdentity";
import SessionTools from "../../../session/components/SessionTools";
import { useThreadCopy } from "./conversation/useThreadCopy";
import { iterationStartOnShow, terminalPlaceholder } from "../../model/nodeStatus";
import { importBlockedReason, SEND_NEEDS_CONTROL } from "../../model/nodeImport";
import ImportFilesModal from "./ImportFilesModal";
import type { TerminalView } from "./types";
import {
  TerminalIdentity,
  GestureVerdictPopover,
  type TerminalCompletion,
} from "./EnlargedTerminalBar";
import { useEnlargedTerminal } from "./useEnlargedTerminal";
import type { FrozenTerminal } from "./conversation/useSessionView";
import { useForegroundSurface } from "../../../shared/lib/useForegroundSurface";
import { isOnScreen } from "../../../shared/lib/foreground";
import { shortcutKbd } from "../../../shared/lib/shortcuts";
import { lazyView } from "../../../shared/lib/lazyView";

const TmuxTerminal = lazyView(() => import("../../../session/components/TmuxTerminal"));

/** #44: the enlarged terminal's drop shadow and backdrop. */
const OVERLAY_SHADOW = "0 30px 80px var(--shadow)";
const OVERLAY_BACKDROP = { background: "var(--dim)", backdropFilter: "blur(4px)" } as const;
/** #44: the light halo an awaiting frame adds, at 18% of the status colour. */
const AWAIT_HALO = "0 0 0 3px color-mix(in srgb, var(--color-st-await) 18%, transparent)";
/** The full screen of the Conversation, named on its button (CORE-354). */
const CONVERSATION_EXPAND_LABELS = { expand: "Expand conversation", collapse: "Collapse conversation" };

/**
 * The terminal inset and the details pane below it, laid out per `terminalView`
 * (#346): minimized bar + full-height details, split, or the « Terminal
 * agrandi » (#44): the same terminal lifted over the whole app.
 */
export default function TerminalSection({
  node,
  nodeName,
  runName,
  runId,
  isArchived = false,
  selectedIter,
  selectedIterStatus,
  sessionName,
  showTerminal,
  terminalView,
  setTerminalView,
  setTerminalLive,
  setTerminalSpectating,
  terminalSpectating = false,
  detailsPane,
  completion,
  sessionTabs,
  conversation = null,
  reply = null,
  frozen = null,
  minRows,
}: {
  node: NodeState;
  nodeName?: string | null;
  /** The Run's name, first in the terminal's identity (« <Run> › <node> »). */
  runName?: string | null;
  runId: string;
  isArchived?: boolean;
  selectedIter: number;
  selectedIterStatus: NodeStatus;
  sessionName: string;
  showTerminal: boolean;
  terminalView: TerminalView;
  setTerminalView: Dispatch<SetStateAction<TerminalView>>;
  setTerminalLive: (live: boolean) => void;
  setTerminalSpectating: (spectating: boolean) => void;
  /** This browser only watches the terminal (ADR-0075): it may import, not
   *  write into the agent's input. */
  terminalSpectating?: boolean;
  detailsPane: ReactNode;
  completion: TerminalCompletion;
  /** The `Terminal | Conversation` tabs at the head of the session zone (CORE-363). */
  sessionTabs?: ReactNode;
  /** The Mode Conversation's thread: shown in the terminal's place, which is
   *  then not mounted. `null`: the terminal, laid out per `terminalView`. */
  conversation?: ReactNode;
  /** The Réponse box at the foot of the session zone, under the Conversation
   *  (CORE-365); `null` when the iteration on screen does not take one. */
  reply?: ReactNode;
  /** A node set aside (ADR-0133): its terminal is its last screen, read only. */
  frozen?: FrozenTerminal | null;
  minRows?: number;
}) {
  // #44: the « Terminal agrandi ». The terminal's own wrapper switches to
  // `position: fixed` (same element, same React parent, no portal), so the
  // xterm instance and its WebSocket survive the round trip; the existing
  // ResizeObserver resizes the grid both ways.
  // The Conversation hides the terminal: it is the Conversation that enlarges
  // then (CORE-354), the session zone lifted over the app, its reply box with it.
  const expanded = terminalView === "expanded" && !conversation;
  const run = runLabel(runName, runId);
  const title = terminalTitle(run, nodeName ?? node.node_id);
  const conversationExpanded = terminalView === "expanded" && !!conversation;
  const collapse = useCallback(() => setTerminalView("split"), [setTerminalView]);
  const toggleExpanded = useCallback(
    () => setTerminalView((v) => (v === "expanded" ? "split" : "expanded")),
    [setTerminalView],
  );
  // CORE-425: the session zone is the surface the Agrandir shortcut aims at
  // when nothing stands above it, as long as it has something to enlarge and
  // is on screen (the inspector keeps the Run pane mounted, hidden, under its
  // Edit tab).
  const enlargeable = showTerminal || !!conversation;
  const rootRef = useRef<HTMLDivElement>(null);
  useForegroundSurface(
    enlargeable
      ? { kind: "target", layer: "terminal", toggle: toggleExpanded, shown: () => isOnScreen(rootRef.current) }
      : null,
  );
  const agrandirKbd = shortcutKbd("agrandir");
  // CORE-354: the session's tools sit right of the tabs, in this slot: the
  // terminal hands its own to it, the Conversation renders its own there.
  const [toolsSlot, setToolsSlot] = useState<HTMLElement | null>(null);
  const threadRef = useRef<HTMLDivElement>(null);
  const threadCopy = useThreadCopy(threadRef);
  // « Fichier importé en cours de Run »: the files dropped on the terminal (or
  // `[]` from its Import button) while the import modal is open.
  const [importFiles, setImportFiles] = useState<File[] | null>(null);
  const importReason = importBlockedReason({
    isArchived,
    selectedIter,
    currentIter: node.iter,
    status: selectedIterStatus,
  });
  const {
    frameRef,
    popoverRef,
    gesturePopover,
    setGesturePopover,
    onFramePointerDownCapture,
    onBackdropPointerDown,
    onBackdropPointerUp,
  } = useEnlargedTerminal(expanded, collapse, importFiles !== null);
  const {
    frameRef: sessionZoneRef,
    onFramePointerDownCapture: onZonePointerDownCapture,
    onBackdropPointerDown: onZoneBackdropPointerDown,
    onBackdropPointerUp: onZoneBackdropPointerUp,
  } = useEnlargedTerminal(conversationExpanded, collapse, importFiles !== null, true);
  const closeImport = useCallback(() => {
    setImportFiles(null);
    // Back to the agent's input, where a sent text waits for Enter; under the
    // Conversation, to its reply box, else to the Import button.
    const xtermInput = frameRef.current?.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea");
    const zone = sessionZoneRef.current;
    const fallback =
      zone?.querySelector<HTMLTextAreaElement>('[data-testid="reply-input"]') ??
      zone?.querySelector<HTMLElement>('[data-testid="term-import"]');
    (xtermInput ?? fallback)?.focus();
  }, [frameRef, sessionZoneRef]);

  // The import window: the terminal's frame holds it (the enlarged terminal's
  // keyboard is the window's while open), the session zone under the
  // Conversation.
  const importModal = importFiles !== null && (
        <ImportFilesModal
          runId={runId}
          nodeId={node.node_id}
          iter={node.iter}
          session={sessionName}
          initialFiles={importFiles}
          blockedReason={importReason}
          sendBlockedReason={terminalSpectating ? SEND_NEEDS_CONTROL : null}
          onClose={closeImport}
        />
      );

  // One element in both modes (only its classes change), so the terminal under
  // it is never remounted. Fixed positioning needs no ancestor with a
  // `transform` / `filter` / `contain` (none today).
  const terminalPane = (
    <div
      ref={frameRef}
      className={
        expanded
          ? "fixed inset-4 z-[41] flex flex-col overflow-hidden rounded border transition-[border-color,box-shadow] duration-[250ms]"
          : "flex h-full flex-col overflow-hidden"
      }
      style={
        expanded
          ? {
              borderColor: `color-mix(in oklab, ${toneColor(nodeStatusTone(node.status))} 50%, var(--line))`,
              boxShadow:
                node.status === "awaiting_user"
                  ? `${AWAIT_HALO}, ${OVERLAY_SHADOW}`
                  : OVERLAY_SHADOW,
            }
          : undefined
      }
      data-testid={expanded ? "terminal-fullsize" : "terminal-pane-wrapper"}
      data-status={expanded ? node.status : undefined}
      role={expanded ? "dialog" : undefined}
      aria-modal={expanded ? true : undefined}
      aria-label={expanded ? `Terminal of ${nodeName ?? node.node_id}` : undefined}
      onPointerDownCapture={onFramePointerDownCapture}
    >
      {showTerminal ? (
        <TmuxTerminal
          session={sessionName}
          title={title}
          expanded={expanded}
          onExpand={toggleExpanded}
          expandKbd={agrandirKbd}
          toolsTarget={sessionTabs && !expanded ? toolsSlot : undefined}
          toolbarIdentity={<TerminalIdentity node={node} nodeName={nodeName} runName={run} iter={selectedIter} />}
          toolbarActions={
            expanded && completion.show ? completion.renderApprove(setGesturePopover) : undefined
          }
          status={selectedIterStatus}
          // CORE-653: a new start while live is a restart in place.
          sessionStart={iterationStartOnShow(node, selectedIter)}
          // #617: the iteration this panel is showing, so a terminal one can
          // read back the pane PDO froze when it reaped the session. The
          // selected iter — not `node.iter` — because the IterSelector can be
          // sitting on an older, long-reaped iteration.
          paneSource={{ runId, nodeId: node.node_id, iter: selectedIter }}
          onLiveSocketChange={setTerminalLive}
          onSpectatingChange={setTerminalSpectating}
          onImportFiles={isArchived ? undefined : setImportFiles}
          importDisabledReason={importReason}
          held={frozen}
          minRows={minRows}
        />
      ) : (
        <div className="flex h-full flex-col" data-mode="dark" data-testid="pending-placeholder">
          <div className="ri-term-bar">
            <Lock size={12} strokeWidth={1.5} aria-hidden />
            <span className="ri-term-bar__session">no session</span>
          </div>
          <div className="ri-term-empty">{terminalPlaceholder(node, selectedIterStatus)}</div>
        </div>
      )}
      {expanded && (
        <GestureVerdictPopover
          gesture={gesturePopover}
          completion={completion}
          iter={selectedIter}
          popoverRef={popoverRef}
        />
      )}
      {!conversation && importModal}
    </div>
  );

  // CORE-354: the Conversation's tools, the same buttons as the terminal's,
  // acting on the thread: its selection, its full screen. No OS terminal here:
  // it opens the agent's TUI on the daemon's machine, a gesture of the Terminal.
  const conversationTools = conversation ? (
    <SessionTools
      onImport={isArchived ? undefined : () => setImportFiles([])}
      importDisabledReason={importReason}
      hasSelection={threadCopy.hasSelection}
      copyFeedback={threadCopy.copyFeedback}
      onCopy={threadCopy.copy}
      copyKbd="Ctrl+C"
      expanded={conversationExpanded}
      onExpand={toggleExpanded}
      expandKbd={agrandirKbd}
      expandLabels={CONVERSATION_EXPAND_LABELS}
    />
  ) : null;
  // The tabs' row: the tabs, then the tools of the tab on screen.
  const sessionHead = (withTools: boolean) =>
    sessionTabs ? (
      <div className="ri-session__head" data-testid="session-head">
        {sessionTabs}
        {withTools && (
          <span className="ri-session__tools" ref={setToolsSlot} data-testid="session-tools">
            {conversationTools}
          </span>
        )}
      </div>
    ) : null;

  // #44: the dimmed backdrop, a sibling under the frame. Not interactive beyond
  // closing: press and release must both land on it.
  const backdrop = expanded ? (
    <div
      className="fixed inset-0 z-40"
      style={OVERLAY_BACKDROP}
      data-testid="terminal-overlay-backdrop"
      onPointerDown={onBackdropPointerDown}
      onPointerUp={onBackdropPointerUp}
    />
  ) : conversationExpanded ? (
    <div
      className="fixed inset-0 z-40"
      style={OVERLAY_BACKDROP}
      data-testid="terminal-overlay-backdrop"
      onPointerDown={onZoneBackdropPointerDown}
      onPointerUp={onZoneBackdropPointerUp}
    />
  ) : null;

  // Minimized view (#346): the session has ended, so prioritise the
  // Outputs. Render a separate declarative subtree — a thin clickable bar
  // + the full-height details pane — with NO `TmuxTerminal` and NO
  // `ResizablePanelGroup`. The non-remount invariant of `TmuxTerminal`
  // (below) is a *live-session* concern (a WS reconnect re-pushes Claude's
  // prompt); for a settled session the WS points at a dead session, so
  // NOT mounting it is harmless and avoids a pointless attach. Isolating
  // `minimized` leaves the live path (split / expanded) fully intact.
  if (terminalView === "minimized" && !conversation) {
    return (
      <div
        ref={rootRef}
        className="flex min-h-0 flex-1 flex-col"
        data-testid="terminal-minimized"
      >
        {sessionHead(false)}
        <button
          type="button"
          onClick={() => setTerminalView("split")}
          data-mode="dark"
          data-testid="term-restore"
          className="ri-term-min"
          title="Show the terminal"
        >
          <Lock size={12} strokeWidth={1.5} aria-hidden />
          <span className="truncate" title={sessionName}>{title}</span>
          <span className="ri-term-min__fill" />
          <span className="ri-term-bar__tag">ended</span>
          <ChevronDown size={12} strokeWidth={1.5} aria-hidden />
        </button>
        {/* detailsPane has an inner h-full wrapper → frame it flex-1 /
            min-h-0 under the bar so it takes the remaining height. */}
        <div className="min-h-0 flex-1 overflow-hidden">{detailsPane}</div>
      </div>
    );
  }

  // Keep `TmuxTerminal` mounted across the enlarge toggle (#44): the split
  // layout stays as it is underneath, and only the terminal's own wrapper lifts
  // out of it (`position: fixed`). The tree is identical in both modes (the
  // backdrop's slot is merely empty in split), so the WebSocket and xterm
  // instance survive the toggle.
  return (
    <ResizablePanelGroup
      orientation="vertical"
      className="min-h-0 flex-1"
      // The overlay lives inside this group: without this, a drag across the
      // hidden separator would resize the split underneath.
      disabled={expanded || conversationExpanded}
    >
      <ResizablePanel id="terminal" defaultSize={45} minSize="100px">
        {backdrop}
        <div
          ref={(el) => {
            sessionZoneRef.current = el;
            rootRef.current = el;
          }}
          className={
            conversationExpanded
              ? "ri-session fixed inset-4 z-[41] overflow-hidden rounded border bg-surface-1"
              : "ri-session"
          }
          // `height: auto`: the inset sizes the frame, not `.ri-session`'s 100%.
          style={conversationExpanded ? { boxShadow: OVERLAY_SHADOW, height: "auto" } : undefined}
          data-testid={conversationExpanded ? "conversation-fullsize" : "session-zone"}
          role={conversationExpanded ? "dialog" : undefined}
          aria-modal={conversationExpanded ? true : undefined}
          aria-label={conversationExpanded ? `Conversation of ${nodeName ?? node.node_id}` : undefined}
          onPointerDownCapture={onZonePointerDownCapture}
        >
          {sessionHead(true)}
          <div className="ri-session__body" ref={threadRef}>
            {conversation ?? terminalPane}
          </div>
          {reply}
          {conversation && importModal}
        </div>
      </ResizablePanel>
      <ResizableHandle />
      <ResizablePanel id="details" defaultSize={55} minSize="100px">
        {detailsPane}
      </ResizablePanel>
    </ResizablePanelGroup>
  );
}
