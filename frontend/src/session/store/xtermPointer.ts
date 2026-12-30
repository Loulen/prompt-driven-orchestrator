import type { Terminal } from "@xterm/xterm";
import { copyToClipboard } from "../../shared/lib/clipboard";
import {
  clipboardKeyAction,
  forcedSelectionEvent,
  isMacPlatform,
  selectedText,
  swallowsMotionReport,
} from "../model/terminalClipboard";
import { ALT_ENTER, newlineKeyAction } from "../model/terminalKeys";

/**
 * #1046: how long after a keyboard copy a native `copy` event with no
 * selection left still belongs to that copy (macOS's Edit-menu delivery).
 */
const LATE_COPY_MS = 1000;

/**
 * The mouse, the clipboard keys and the wheel of a terminal pane, on its
 * `container`: selection owned by the browser even under tmux mouse mode,
 * Ctrl+C writing the cleaned selection, Ctrl+V handed to the browser's paste (a pasted file opens
 * the node's import, text goes to xterm), the wheel scrolling
 * xterm's own buffer unless tmux tracks the mouse, Shift+Enter sent as a new
 * line (Alt+Enter's sequence). Returns the cleanup.
 */
export function wirePointerAndKeys(term: Terminal, container: HTMLElement): () => void {
  // #772: copy/paste from the pane. tmux mouse mode (enabled by the daemon so
  // the wheel scrolls tmux scrollback) makes xterm.js report every drag to the
  // pty instead of selecting: the text ends up in tmux's paste buffer on the
  // daemon host, xterm drops tmux's OSC 52 reply, and Ctrl+Shift+C copies "".
  // Rewrite a plain mousedown into the platform's "force selection" form in
  // capture phase, before xterm's own listeners, so the browser owns the drag
  // while the wheel path below stays untouched. Shift/Option+drag already
  // worked and still does.
  const isMac = isMacPlatform();
  const handleMouseDown = (e: MouseEvent) => {
    const clone = forcedSelectionEvent(e, {
      mouseTrackingActive: term.modes.mouseTrackingMode !== "none",
      isMac,
    });
    if (!clone) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    e.target?.dispatchEvent(clone);
  };
  container.addEventListener("mousedown", handleMouseDown, { capture: true });

  // #788: with all-motion tracking xterm reports every buttonless pointer
  // move to the pty and clears its own selection on that "user input", so
  // the selection made above dies as soon as the pointer moves again. Stop
  // such moves in capture phase; drags, clicks and the wheel still go through.
  const handleMouseMove = (e: MouseEvent) => {
    if (
      swallowsMotionReport(e, {
        hasSelection: term.hasSelection(),
        mouseTrackingActive: term.modes.mouseTrackingMode !== "none",
      })
    ) {
      e.stopImmediatePropagation();
    }
  };
  container.addEventListener("mousemove", handleMouseMove, { capture: true });

  // #1046: the last keyboard copy, so a native `copy` that arrives after the
  // selection is gone (macOS delivers Cmd+C through the Edit menu, late) puts
  // the same text on the clipboard instead of the empty string xterm would.
  let lastKeyboardCopy: { text: string; at: number } | null = null;

  // #1046: every other copy (Ctrl+Shift+C, the context menu) goes through the
  // native copy event. Serve it before xterm does, with the same cleaned text
  // as the shortcut and the Copy button.
  const handleNativeCopy = (e: ClipboardEvent) => {
    if (!e.clipboardData) return;
    let text: string;
    if (term.hasSelection()) text = selectedText(term);
    else if (lastKeyboardCopy && Date.now() - lastKeyboardCopy.at < LATE_COPY_MS) text = lastKeyboardCopy.text;
    else return;
    e.clipboardData.setData("text/plain", text);
    e.preventDefault();
    e.stopPropagation();
  };
  container.addEventListener("copy", handleNativeCopy, { capture: true });

  // Ctrl+C with a selection copies it (SIGINT otherwise); Ctrl+V pastes like
  // Ctrl+Shift+V instead of sending ^V, which Claude Code reads as "paste
  // image". Paste hands the key to the browser, whose native paste event
  // xterm serves for text (a pasted file goes to `TmuxTerminal`'s import,
  // CORE-280); copy goes through copyToClipboard, whose
  // execCommand fallback works over plain http on a remote daemon.
  term.attachCustomKeyEventHandler((ev) => {
    // CORE-284: Shift+Enter inserts a new line instead of submitting. Inject
    // ESC CR through term.input, so it reaches the socket via the usual onData
    // path (socket state and canType checks). The keypress must be refused
    // too: after a refused keydown xterm 6 handles the keypress itself and
    // would send \r right after the new line.
    const newline = newlineKeyAction(ev);
    if (newline === "newline") {
      ev.preventDefault();
      term.input(ALT_ENTER);
      return false;
    }
    if (newline === "swallow") return false;
    const action = clipboardKeyAction(ev, {
      hasSelection: term.hasSelection(),
      isMac,
    });
    if (action === "copy") {
      // #1046: write the selection ourselves, then drop it so the next Ctrl+C
      // is a SIGINT again. Waiting for the native copy event lost it on
      // macOS: Cmd+C reaches the page through the Edit menu, after the
      // selection was cleared, and xterm copied an empty string. The key is
      // consumed, and a late native copy gets the same text (above).
      ev.preventDefault();
      const text = selectedText(term);
      lastKeyboardCopy = { text, at: Date.now() };
      void copyToClipboard(text);
      term.clearSelection();
      return false;
    }
    if (action === "paste") return false;
    return true;
  });

  // xterm.js's own viewport handler translates wheel into Application-Cursor
  // arrow-key escapes (ESC O A / ESC O B) when the inner buffer is in
  // alt-screen mode + DECCKM — which is the normal case for any TUI we host
  // (Claude Code, vim, less, etc.). Real wheel events fire on .xterm-screen
  // deep inside the container, so a bubble-phase listener here would arrive
  // *after* xterm's handler has already pushed those bytes to the WS. We
  // register in capture phase so we run first and can stopImmediatePropagation
  // before xterm's handler sees the event.
  //
  // However, when tmux has mouse mode enabled, it requests mouse tracking
  // from the terminal. In that mode xterm.js correctly encodes wheel events
  // as mouse-report escape sequences (not arrow keys). We must let those
  // through so tmux can enter copy-mode and scroll its own scrollback.
  //
  // A grid taller than its area (`wireLayout`) scrolls in it first: the browser
  // scrolls the area, the pane gets the wheel once the area is at its end.
  const areaScrolls = (deltaY: number) => {
    if (deltaY === 0 || getComputedStyle(container).overflowY !== "auto") return false;
    const below = container.scrollHeight - container.clientHeight - container.scrollTop;
    return deltaY < 0 ? container.scrollTop > 0 : below > 1;
  };
  const handleWheel = (e: WheelEvent) => {
    if (e.ctrlKey || e.shiftKey || e.metaKey) return;
    if (areaScrolls(e.deltaY)) {
      e.stopImmediatePropagation();
      return;
    }
    if (term.modes.mouseTrackingMode !== "none") return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (term.buffer.active.type === "alternate") return;
    const lines = Math.round(e.deltaY / 25) || (e.deltaY > 0 ? 1 : -1);
    term.scrollLines(lines);
  };
  container.addEventListener("wheel", handleWheel, {
    passive: false,
    capture: true,
  });

  return () => {
    container.removeEventListener("wheel", handleWheel, { capture: true });
    container.removeEventListener("mousedown", handleMouseDown, { capture: true });
    container.removeEventListener("mousemove", handleMouseMove, { capture: true });
    container.removeEventListener("copy", handleNativeCopy, { capture: true });
  };
}
