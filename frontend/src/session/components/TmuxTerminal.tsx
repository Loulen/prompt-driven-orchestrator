import { useCallback, useEffect, useRef, type ClipboardEvent, type ReactNode } from "react";
import { Lock, RefreshCw } from "lucide-react";
import { Tooltip } from "../../shared/ui/tooltip";
import { Button } from "../../shared/ui/kit";
import { attachSession } from "../api/sessions";
import { isWatching, READ_ONLY_HINT, readOnlyHint, readOnlyOf } from "../model/terminalRole";
import {
  noTerminalYet,
  paneIndicator,
  REAPED_STATUSES,
  TERMINAL_TYPOGRAPHY_RESET,
  type PaneSource,
  type Unattached,
} from "../model/terminalPane";
import {
  CONNECTION_CLOSED_LABEL,
  isLive,
  isVeiled,
  RECONNECT_LABEL,
  sessionCameBack,
  type SessionMark,
} from "../model/terminalConnection";
import { pastedFiles } from "../model/terminalClipboard";
import { usePaneMode } from "../store/usePaneMode";
import { useXtermSession } from "../store/useXtermSession";
import { useFileDropTarget } from "../../skill/store/useFileDropTarget";
import { DropOverlay } from "../../skill/components/SkillFileDropZone";
import TerminalToolbar from "./TerminalToolbar";
import { toast } from "../../shared/ui/toast";

export type { PaneSource } from "../model/terminalPane";

interface Props {
  session: string;
  /** See `TerminalToolbar`. */
  sessionLabel?: string;
  /** The terminal's identity as text (« <Run> › <subject> »), in place of the
   *  session name in the bar; see `TerminalToolbar`. */
  title?: string;
  expanded?: boolean;
  onExpand?: () => void;
  /** The key that toggles the full screen, on its button in both states
   *  (CORE-425); absent: « Esc » on Collapse only. */
  expandKbd?: string;
  status?: string;
  /** When the session it shows started (its iteration's `started_at`): a
   *  change while the node stays live is a restart in place, the terminal
   *  reconnects to the new session (CORE-653). Omit ⇒ only a status turning
   *  live again counts. */
  sessionStart?: string | null;
  /** #617: where to read the post-mortem pane once the node's iteration is
   *  terminal. Omit ⇒ live attach only (the Run shell has no node identity). */
  paneSource?: PaneSource;
  /** #588: tells the parent whether a live PTY socket is open (`true`) or the
   *  pane is a frozen snapshot / disconnected (`false`), so the awaiting banner
   *  can say « reply below and press Enter » only when Enter can reach anything. */
  onLiveSocketChange?: (live: boolean) => void;
  /** #870: tells the parent whether this browser is a spectator of the live
   *  terminal, so the awaiting banner says « take control to reply » instead of
   *  « reply below ». */
  onSpectatingChange?: (spectating: boolean) => void;
  /** #44: the node's identity (status dot, name, iteration, status badge), at
   *  the head of the toolbar, in place of the connection dot. */
  toolbarIdentity?: ReactNode;
  /** #44: extra gestures at the right of the toolbar, before Copy. */
  toolbarActions?: ReactNode;
  /** A gesture at the very end of the toolbar, after a separator. */
  toolbarEnd?: ReactNode;
  /** Files given to the node: dropped or pasted on the terminal (with the
   *  files), or asked for with the Import button (empty list). Omit ⇒ no import here (the
   *  Run shell, the assistant). */
  onImportFiles?: (files: File[]) => void;
  /** Set when the node cannot receive files right now (no live session): the
   *  Import button is off and says why. */
  importDisabledReason?: string | null;
  /** CORE-124: what the font is multiplied by (the Zoom du terminal of a
   *  Session hébergée, times its host's zoom); `1` by default. */
  fontScale?: number;
  /** The fewest rows its session is given (`AGENT_MIN_ROWS` for a node's
   *  agent): a shorter area scrolls. */
  minRows?: number;
  /** CORE-354: where the toolbar's tools go instead of its bar (the row of the
   *  node panel's tabs); see `TerminalToolbar`. */
  toolsTarget?: HTMLElement | null;
  /** The session is stopped whatever its status (a node set aside, ADR-0133):
   *  its last screen, read only, its bar saying why (`as`), `footer` under it. */
  held?: { as: string; footer?: ReactNode } | null;
  /** Set while there is no session to connect to yet (a Session hébergée that
   *  starts or is set aside, or whose state is being asked): no connection is opened, and it
   *  connects once unset. */
  unattached?: Unattached;
}

/** A session's inline terminal (ADR-0005): the live PTY, or its frozen pane. */
export default function TmuxTerminal({
  session,
  sessionLabel,
  title,
  expanded = false,
  onExpand,
  expandKbd,
  status,
  sessionStart,
  paneSource,
  onLiveSocketChange,
  onSpectatingChange,
  toolbarIdentity,
  toolbarActions,
  toolbarEnd,
  onImportFiles,
  importDisabledReason,
  fontScale = 1,
  minRows,
  toolsTarget,
  held = null,
  unattached,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const pane = usePaneMode(session, status, paneSource, held !== null);
  const { frozen, reprobe } = pane;
  const mode = unattached ?? pane.mode;
  const xterm = useXtermSession(containerRef, session, mode, frozen, fontScale, minRows);
  const { connected, termRole, reconnect } = xterm;

  // ADR-0083 §5: a live terminal whose connection fell is veiled. A node that
  // settles under the user's eyes loses its session on purpose: no veil.
  const settled =
    paneSource !== undefined && ((status !== undefined && REAPED_STATUSES.has(status)) || held !== null);
  const veiled = isVeiled(mode, xterm.dropped, settled);

  // A settled node whose live socket fell (the daemon reaped its session) reads
  // the pane it froze, as it would on its next selection — not a « disconnected »
  // xterm ending on tmux's `[exited]`. The socket closes before the status
  // arrives: whichever comes last decides.
  const wasConnected = useRef(false);
  useEffect(() => {
    if (mode !== "live") {
      wasConnected.current = false;
      return;
    }
    if (connected) {
      wasConnected.current = true;
      return;
    }
    if (settled && wasConnected.current) {
      wasConnected.current = false;
      reprobe();
    }
  }, [mode, connected, settled, reprobe]);

  // While veiled, the probe reopens the socket on its own (its backoff); back
  // on the tab or online, a fresh socket is opened at once, which also covers
  // a socket the daemon closed for good.
  useEffect(() => {
    if (!veiled) return;
    const wake = () => {
      if (document.visibilityState !== "hidden") reconnect();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("online", wake);
    return () => {
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("online", wake);
    };
  }, [veiled, reconnect]);

  // The node's session came back under the same name (a restart, a recovery,
  // a Restart clean in place, CORE-653): a socket that fell with the old one
  // reconnects by itself. The comeback waits for the veil's grace: a session
  // restarted in place records its new start before its tmux session exists,
  // and the old socket's close may only just have arrived. Another session, or
  // a node no longer live, has no comeback pending.
  const previousMark = useRef<SessionMark & { session: string }>({ session, status, startedAt: sessionStart });
  const comebackPending = useRef(false);
  const dropped = mode === "live" && xterm.dropped;
  useEffect(() => {
    const previous = previousMark.current;
    const next = { session, status, startedAt: sessionStart };
    previousMark.current = next;
    if (previous.session !== session || !isLive(status)) comebackPending.current = false;
    else if (sessionCameBack(previous, next)) comebackPending.current = true;
    if (dropped && comebackPending.current) {
      comebackPending.current = false;
      reconnect();
    }
  }, [session, status, sessionStart, dropped, reconnect]);

  // #588: report the live-socket state to the parent (banner hint A1 vs A4).
  useEffect(() => {
    onLiveSocketChange?.(mode === "live" && connected);
  }, [mode, connected, onLiveSocketChange]);

  const handleDetach = useCallback(async () => {
    try {
      await attachSession(session);
    } catch (e) {
      // A refusal reads as its Phrase de refus (the ApiError's message).
      toast(e instanceof Error ? e.message : "Couldn't open the terminal in a window.", "error");
    }
  }, [session]);

  const waitsForSession = noTerminalYet(mode);
  const { statusLabel } = paneIndicator(mode, connected, status, frozen, held?.as);
  // A spectator, or a connection that may read the session but never type in
  // it (`readOnly` says why), whatever its role.
  const spectating = mode === "live" && isWatching(termRole);
  const readOnly = mode === "live" ? readOnlyOf(termRole) : undefined;
  // Refused at its opening: no terminal at all, and nothing to drive from here.
  const refusal = mode === "live" ? xterm.refusal : null;
  const watchers =
    mode === "live" && termRole.role === "pilot" ? termRole.spectators : 0;

  // #870: report the spectator state to the parent (banner hint).
  useEffect(() => {
    onSpectatingChange?.(spectating);
  }, [spectating, onSpectatingChange]);

  // A file dropped anywhere on the terminal opens the import, pre-filled.
  // Always claimed while an import handler exists, so a missed drop never
  // navigates the tab to the file; the modal says when the node cannot take it.
  // A read-only connection imports nothing: its drop is claimed and dropped.
  const handleFileDrop = useCallback(
    (dt: DataTransfer) => {
      if (!readOnly) onImportFiles?.(Array.from(dt.files));
    },
    [onImportFiles, readOnly],
  );
  const { dragging: fileDrag, handlers: dropHandlers } = useFileDropTarget(handleFileDrop);
  const importEnabled = onImportFiles !== undefined;

  // CORE-280: an image pasted on the terminal (Ctrl+V, Cmd+V, the context
  // menu) opens the import the same way. Caught on the way down, before xterm's
  // own listener on its textarea, so no bracketed paste reaches the pty; a text
  // paste is left to xterm untouched. Only a paste into the screen: a field of
  // the toolbar (or a portal under it) keeps its own paste.
  const handlePaste = useCallback(
    (e: ClipboardEvent<HTMLDivElement>) => {
      if (!(e.target instanceof Node) || !containerRef.current?.contains(e.target)) return;
      const files = pastedFiles(e.clipboardData);
      if (files.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      if (!readOnly) onImportFiles?.(files);
    },
    [onImportFiles, readOnly],
  );

  return (
    // An always-dark screen, whatever the theme: a lit display, its session
    // bar inside it (the dark tokens hold under `data-mode`).
    <div
      className="relative flex flex-1 flex-col overflow-hidden"
      data-mode="dark"
      data-testid="tmux-terminal"
      {...(importEnabled ? { ...dropHandlers, onPasteCapture: handlePaste } : {})}
    >
      {importEnabled && !readOnly && fileDrag !== null && (
        <DropOverlay
          count={fileDrag}
          title={`Drop to import ${fileDrag} file${fileDrag === 1 ? "" : "s"} into this node`}
          hint={importDisabledReason ?? "You review them before anything is written"}
        />
      )}
      <TerminalToolbar
        session={session}
        sessionLabel={sessionLabel}
        title={title}
        statusLabel={statusLabel}
        connected={connected}
        spectating={spectating}
        takeControlRefusal={readOnly}
        takenOver={xterm.takenOver}
        watchers={watchers}
        hasSelection={xterm.hasSelection}
        copyFeedback={xterm.copyFeedback}
        expanded={expanded}
        onDetach={mode !== "frozen" && !waitsForSession && !readOnly && !refusal ? () => void handleDetach() : undefined}
        onExpand={onExpand}
        expandKbd={expandKbd}
        onCopy={xterm.copySelection}
        onTakeControl={xterm.takeControl}
        identity={toolbarIdentity}
        actions={toolbarActions}
        end={toolbarEnd}
        onImport={onImportFiles && !readOnly && !refusal ? () => onImportFiles([]) : undefined}
        importDisabledReason={importDisabledReason}
        toolsTarget={toolsTarget}
      />

      {/* Terminal container. #867: the read-only hint is always mounted and
          only enabled for a spectator — unwrapping the container instead would
          remount it and lose the xterm inside. A spectator's grid may be larger
          than the area at the font floor: then the area scrolls. */}
      <div className="relative flex min-h-0 flex-1 flex-col">
        <Tooltip content={readOnly ? readOnlyHint(readOnly) : READ_ONLY_HINT} disabled={!spectating}>
          <div
            ref={containerRef}
            // Out of the app's zoom (see `useXtermSession`): the font carries the scale.
            className={`ri-term-screen pdo-unzoom min-h-0 flex-1${termRole.role === "spectator" && mode === "live" ? " overflow-auto" : ""}`}
            style={TERMINAL_TYPOGRAPHY_RESET}
            data-testid="xterm-container"
            data-role={mode === "live" ? termRole.role : undefined}
            data-font-scale={fontScale}
          />
        </Tooltip>
        {waitsForSession && (
          <div
            className="absolute inset-0 z-10 flex items-center justify-center px-6 text-center text-sm text-text-2"
            data-testid="term-starting"
            role="status"
          >
            {waitsForSession}
          </div>
        )}
        {/* Typing into a dead socket goes nowhere: say so over the pane, which
            stays readable underneath, and offer the way back. */}
        {refusal !== null && (
          <div
            className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-2.5 bg-surface-0/60 px-6 text-center backdrop-blur-sm"
            data-testid="term-refusal"
            role="status"
          >
            <Lock size={16} strokeWidth={1.5} className="text-text-3" aria-hidden />
            <span className="text-sm text-text-2">{refusal}</span>
          </div>
        )}
        {veiled && refusal === null && (
          <div
            className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-2.5 bg-surface-0/60 backdrop-blur-sm"
            data-testid="term-veil"
            role="status"
          >
            <span className="text-sm text-text-2">{CONNECTION_CLOSED_LABEL}</span>
            <Button icon={RefreshCw} size="sm" onClick={reconnect} data-testid="term-reconnect">
              {RECONNECT_LABEL}
            </Button>
          </div>
        )}
      </div>
      {mode === "frozen" && held?.footer}
    </div>
  );
}
