import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { consumeTerminalFocus } from "../model/terminalFocusIntent";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import "@xterm/xterm/css/xterm.css";
import { useCopySelection } from "./useCopySelection";
import { resizeAvoidingAltBufferCorruption } from "../model/altBufferResize";
import {
  isTakenOver,
  parseRoleFrame,
  SOLO,
  isWatching,
  readOnlyOf,
  TAKE_CONTROL_FRAME,
  TAKE_CONTROL_REQUESTED,
  TAKEN_OVER_NOTICE_MS,
  type TerminalRole,
} from "../model/terminalRole";
import { posteId } from "../model/poste";
import { isHeartbeatFrame, TERMINAL_SILENCE_MS, VEIL_GRACE_MS } from "../model/terminalConnection";
import { BASE_FONT_SIZE, MIN_SPECTATOR_FONT_SIZE, spectatorFontSize } from "../model/spectatorFit";
import { uiZoom, useUiScale } from "../../lib/uiScale";
import { useTerminalTheme } from "./useTerminalTheme";
import { terminalTheme } from "../model/terminalTheme";
import { cssToken } from "../../lib/cssColor";
import {
  sendResize,
  TERMINAL_INSET_PX,
  frozenPaneText,
  type FrozenPane,
  type PaneMode,
} from "../model/terminalPane";
import { openProbedSocket, type ProbedSocket } from "../../shared/http/probedSocket";
import { wirePointerAndKeys } from "./xtermPointer";
import { usePtyRefusal } from "./usePtyRefusal";

/** The `performance` mark of a terminal's first byte. */
export const TERMINAL_READY_MARK = "terminal:pret";

/** What the xterm of one session exposes to its toolbar. */
export interface XtermSession {
  connected: boolean;
  /** ADR-0083 §5: the live socket was open and fell (closed, offline, or
   *  silent) at least {@link VEIL_GRACE_MS} ago, and no socket opened since. */
  dropped: boolean;
  /** Open a fresh socket on the same session, in the same xterm (the veil's
   *  Reconnect). */
  reconnect: () => void;
  /** The Phrase de refus of a terminal this browser may not open at all. */
  refusal: string | null;
  /** #867: the role the daemon gave this socket. */
  termRole: TerminalRole;
  /** #870: « Another browser took control », up for a few seconds after this
   *  browser lost the hand. */
  takenOver: boolean;
  /** #772: xterm's selection lives outside React. */
  hasSelection: boolean;
  copyFeedback: "copied" | "failed" | null;
  copySelection: () => void;
  takeControl: () => void;
}

/**
 * The terminal's font size at the UI scale: the type scale's `--fs-xs`. The
 * terminal is drawn out of the app's CSS zoom (`.pdo-unzoom`): xterm maps the
 * pointer to its cells in screen pixels, and under a zoom the selection drifted
 * from the mouse. The scale goes in the font instead.
 */
function baseFontSize(): number {
  const size = Number.parseFloat(cssToken("--fs-xs", `${BASE_FONT_SIZE}px`));
  return (Number.isFinite(size) ? size : BASE_FONT_SIZE) * uiZoom();
}

/**
 * The xterm of a session and its PTY socket (`WS /sessions/<session>/pty`): the
 * live attach, or — for a frozen pane — the snapshot written straight into the
 * same xterm with no socket at all (#617).
 */
export function useXtermSession(
  containerRef: RefObject<HTMLDivElement | null>,
  session: string,
  mode: PaneMode,
  frozen: FrozenPane | null,
  fontScale = 1,
): XtermSession {
  const terminalRef = useRef<Terminal | null>(null);
  // The grid's layout (fit, or the spectator's font), run again on a new UI
  // scale: the terminal is drawn out of the app's zoom, its font carries it.
  const layoutRef = useRef<(() => void) | null>(null);
  const scale = useUiScale();
  // CORE-124: the Zoom du terminal, times the host's: the font carries it too.
  // A ref, read by the layout the xterm callbacks hold.
  const fontScaleRef = useRef(fontScale);
  const fontSize = () => baseFontSize() * fontScaleRef.current;
  useEffect(() => {
    fontScaleRef.current = fontScale;
    layoutRef.current?.();
  }, [scale, fontScale]);
  useTerminalTheme(terminalRef);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const wsRef = useRef<ProbedSocket | null>(null);
  const [connected, setConnected] = useState(false);
  // ADR-0083 §5: the session whose live socket fell, until one opens again.
  // Keyed by session, so another session starts unveiled.
  const [droppedSession, setDroppedSession] = useState<string | null>(null);
  // Opens a fresh socket in place of the live one (Reconnect, back on the tab
  // or online while veiled): the xterm, and what it shows, stay.
  const reattachRef = useRef<(() => void) | null>(null);
  const reconnect = useCallback(() => reattachRef.current?.(), []);
  // #867: the ref is what the xterm callbacks read (they outlive renders); the
  // state drives the toolbar.
  const [termRole, setTermRole] = useState<TerminalRole>(SOLO);
  const roleRef = useRef<TerminalRole>(SOLO);
  const [takenOver, setTakenOver] = useState(false);
  const takenOverTimer = useRef<number | null>(null);
  const [hasSelection, setHasSelection] = useState(false);
  const { copyFeedback, copySelection } = useCopySelection(terminalRef);
  const { refusal, askWhy, admitted } = usePtyRefusal(session);

  // #870: a spectator takes control, with no confirmation nor optimistic change (the daemon's
  // new role flips the toolbar). A read-only connection never asks: it would not get the hand.
  const takeControl = useCallback(() => {
    if (readOnlyOf(roleRef.current) !== undefined) return;
    wsRef.current?.send(TAKE_CONTROL_FRAME);
  }, []);

  // The same gesture asked from outside the terminal: the toast of a send the
  // daemon refused because this browser only watches.
  useEffect(() => {
    const onRequest = (event: Event) => {
      if ((event as CustomEvent<{ session?: string }>).detail?.session === session) takeControl();
    };
    window.addEventListener(TAKE_CONTROL_REQUESTED, onRequest);
    return () => window.removeEventListener(TAKE_CONTROL_REQUESTED, onRequest);
  }, [session, takeControl]);

  useEffect(() => {
    if (!containerRef.current) return;
    if (mode === "probing") return;
    const container = containerRef.current;

    const isFrozen = mode === "frozen";

    const term = new Terminal({
      // A frozen pane has no cursor to blink — the session it belonged to is gone.
      cursorBlink: !isFrozen,
      // Nothing to type into: the socket is not opened at all below.
      disableStdin: isFrozen,
      fontFamily: "'Geist Mono', monospace",
      // An always-dark screen, whatever the mode of the interface.
      theme: terminalTheme(),
      allowTransparency: false,
      scrollback: 5000,
      // #772: on macOS Option+drag is xterm's "force selection while the pty
      // tracks the mouse" modifier only with this on; off it means column select.
      // `forcedSelectionEvent` relies on it.
      macOptionClickForcesSelection: true,
    });
    // The grid's size: the type scale's, times the UI scale (`baseFontSize`) and
    // the zoom (`fontScale`).
    term.options.fontSize = fontSize();

    const fitAddon = new FitAddon();
    const webLinksAddon = new WebLinksAddon();

    term.loadAddon(fitAddon);
    term.loadAddon(webLinksAddon);

    term.open(container);
    // #911: the grid started flush against the panel's edge, and the first
    // column read clipped (`mplementer:`). The inset goes on xterm's own element,
    // whose padding FitAddon subtracts — padding the container instead would be
    // counted as grid width and push the last column out.
    if (term.element) term.element.style.paddingLeft = `${TERMINAL_INSET_PX}px`;
    fitAddon.fit();

    terminalRef.current = term;
    fitAddonRef.current = fitAddon;
    // CORE-494: opened by a mouse click, the terminal takes the keyboard.
    if (!isFrozen && consumeTerminalFocus()) term.focus();

    // #772 / #788: the mouse, the clipboard keys and the wheel of the pane.
    const stopPointer = wirePointerAndKeys(term, container);

    const selectionDisposable = term.onSelectionChange(() => {
      setHasSelection(term.hasSelection());
    });

    // #617: a frozen pane opens **no** socket. Attaching a PTY to a session the
    // daemon already reaped is what put tmux's `can't find session:` on the primary
    // surface of every finished node; the snapshot is written straight into the same
    // xterm instead, so scrollback, colours and selection all keep working.
    //
    // ADR-0083: the PTY opens through the probe. Closed by the daemon, it stays
    // closed; dropped by a daemon that restarted, it reattaches once it answers.
    // §5: a socket silent for 30 s (the daemon beats every 10 s), or whose
    // browser went offline, counts as dropped too, and reattaches the same way.
    const ptyPath = `/sessions/${encodeURIComponent(session)}/pty?poste=${encodeURIComponent(posteId())}`;
    // The live socket: replaced in place by a reattachment, so everything
    // below reads it when called.
    let ws: ProbedSocket | null = null;

    if (isFrozen) {
      term.write(frozenPaneText(frozen?.content ?? ""));
    }

    // #867: size the grid for the current role. Pilot and solo fit their own
    // area at the normal font, as always. A spectator takes the pilot's exact
    // grid — and tells its own PTY so, which is what removes tmux's cropping and
    // dots — with the font shrunk to fit, down to the floor; below it the area
    // scrolls.
    //
    // #771: a live pane in the alternate screen may be in the state xterm's
    // resize corrupts (see `altBufferResize.ts`); the helper resets it first and
    // runs the resize once xterm has processed the reset. A frozen pane has no
    // alternate screen to reset, and nothing to redraw it — plain fit.
    const layout = () => {
      const current = roleRef.current;
      if (current.role === "spectator") {
        const pilot = current.pilot;
        const size = spectatorFontSize(
          pilot,
          (candidate) => {
            term.options.fontSize = candidate;
            return fitAddon.proposeDimensions();
          },
          fontSize(),
          MIN_SPECTATOR_FONT_SIZE * uiZoom(),
        );
        term.options.fontSize = size;
        resizeAvoidingAltBufferCorruption(term, pilot, () => {
          term.resize(pilot.cols, pilot.rows);
          if (ws) sendResize(ws, pilot);
        });
        return;
      }
      if (term.options && term.options.fontSize !== fontSize()) {
        term.options.fontSize = fontSize();
      }
      const apply = () => {
        fitAddon.fit();
        if (ws) sendResize(ws, fitAddon.proposeDimensions());
      };
      if (!ws) {
        apply();
        return;
      }
      resizeAvoidingAltBufferCorruption(term, fitAddon.proposeDimensions(), apply);
    };

    const clearTakenOver = () => {
      if (takenOverTimer.current !== null) {
        window.clearTimeout(takenOverTimer.current);
        takenOverTimer.current = null;
      }
      setTakenOver(false);
    };

    const applyRole = (next: TerminalRole) => {
      if (isTakenOver(roleRef.current, next)) {
        clearTakenOver();
        setTakenOver(true);
        takenOverTimer.current = window.setTimeout(() => {
          takenOverTimer.current = null;
          setTakenOver(false);
        }, TAKEN_OVER_NOTICE_MS);
      } else if (next.role !== "spectator") {
        clearTakenOver();
      }
      roleRef.current = next;
      setTermRole(next);
      layout();
    };

    // A closed socket has no role left: back to the plain fit.
    const dropRole = () => {
      setConnected(false);
      if (roleRef.current.role !== "solo") applyRole(SOLO);
    };
    // The cleanup below closes the socket on purpose: no fall to veil.
    let disposed = false;
    // A socket of this terminal was open: a fall after it is veiled, once the
    // grace is over and the socket is still down.
    let everOpened = false;
    let veilTimer: number | undefined;
    let ready = false;

    const onData = (data: string | ArrayBuffer) => {
      if (data instanceof ArrayBuffer) {
        if (!ready) {
          ready = true;
          performance.mark?.(TERMINAL_READY_MARK);
        }
        term.write(new Uint8Array(data));
      } else {
        // Text frames carry the daemon's control messages (the role, the
        // beat); anything else is written as before.
        if (isHeartbeatFrame(data)) return;
        const role = parseRoleFrame(data);
        if (role) applyRole(role);
        else term.write(data);
      }
    };

    const attach = () => {
      const previous = ws;
      const socket = openProbedSocket(ptyPath, { reconnect: "after-drop", silenceMs: TERMINAL_SILENCE_MS });
      let opened = false;
      ws = socket;
      wsRef.current = socket;
      // Closed on purpose: its last state is ignored below.
      previous?.close();
      socket.onState((state) => {
        if (disposed || ws !== socket) return;
        if (state === "ouvert") {
          everOpened = opened = true;
          window.clearTimeout(veilTimer);
          setConnected(true);
          setDroppedSession(null);
          admitted();
          sendResize(socket, fitAddon.proposeDimensions());
        } else {
          dropRole();
          if (everOpened) {
            window.clearTimeout(veilTimer);
            veilTimer = window.setTimeout(() => setDroppedSession(session), VEIL_GRACE_MS);
          }
          if (!opened) askWhy(); // refused at its upgrade?
        }
      });
      socket.onMessage((data) => {
        if (ws === socket) onData(data);
      });
    };
    if (!isFrozen) attach();
    reattachRef.current = isFrozen ? null : attach;

    // ADR-0075 §3: a spectator, or a connection that may only read the session, is read-only.
    // The daemon drops its input anyway; not sending it keeps the pane's echo honest.
    const canType = () => !isWatching(roleRef.current);

    const inputDisposable = term.onData((data) => {
      if (ws && ws.state === "ouvert" && canType()) {
        const encoder = new TextEncoder();
        ws.send(encoder.encode(data));
      }
    });

    const binaryDisposable = term.onBinary((data) => {
      if (ws && ws.state === "ouvert" && canType()) {
        const buffer = new Uint8Array(data.length);
        for (let i = 0; i < data.length; i++) {
          buffer[i] = data.charCodeAt(i);
        }
        ws.send(buffer);
      }
    });

    const resizeObserver = new ResizeObserver(layout);
    resizeObserver.observe(container);
    layoutRef.current = layout;

    return () => {
      stopPointer();
      selectionDisposable.dispose();
      setHasSelection(false);
      resizeObserver.disconnect();
      inputDisposable.dispose();
      binaryDisposable.dispose();
      disposed = true;
      window.clearTimeout(veilTimer);
      setDroppedSession(null); // the fall was this socket's: the next attach starts unveiled
      reattachRef.current = null;
      ws?.close();
      roleRef.current = SOLO;
      setTermRole(SOLO);
      clearTakenOver();
      layoutRef.current = null;
      term.dispose();
      terminalRef.current = null;
      fitAddonRef.current = null;
      wsRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session, mode, frozen]);

  return {
    connected,
    dropped: droppedSession === session,
    reconnect,
    refusal,
    termRole,
    takenOver,
    hasSelection,
    copyFeedback,
    copySelection: () => void copySelection(),
    takeControl,
  };
}
