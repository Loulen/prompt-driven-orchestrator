import type { Terminal } from "@xterm/xterm";

// Copy / paste plumbing for the xterm pane (#772).
//
// The daemon turns tmux mouse mode on for every node session so the wheel
// scrolls tmux's scrollback. Side effect: xterm.js honours the mouse-tracking
// request and reports every drag to the pty instead of building a browser
// selection. tmux then copies the text into *its* paste buffer on the daemon
// host and tries to hand it back with OSC 52, which xterm.js core drops. The
// user sees no highlight, Ctrl+Shift+C copies an empty string, and on a remote
// daemon the text is simply gone. Everything here is DOM-only and pure so it
// can be unit-tested without an xterm instance.

export function isMacPlatform(nav: Pick<Navigator, "platform" | "userAgent"> = navigator): boolean {
  return /Mac|iPhone|iPad|iPod/.test(nav.platform ?? "") || /Mac OS X/.test(nav.userAgent ?? "");
}

/** Events we re-dispatched ourselves; never rewrite them a second time. */
const forced = new WeakSet<Event>();

/**
 * xterm.js only lets the browser own a drag while the pty has mouse tracking
 * on when `shouldForceSelection` sees the platform modifier (Shift on
 * Linux/Windows, Option on macOS with `macOptionClickForcesSelection`). Build
 * the event that carries it, so a *plain* drag selects in the page and the
 * wheel keeps flowing to tmux untouched. Returns `null` when the event must
 * pass through as-is (mouse tracking off, already forced, not a select button).
 */
export function forcedSelectionEvent(
  e: MouseEvent,
  opts: { mouseTrackingActive: boolean; isMac: boolean },
): MouseEvent | null {
  if (!opts.mouseTrackingActive) return null;
  if (forced.has(e)) return null;
  // Primary button drags select; right button opens the context menu whose
  // paste path xterm handles itself. Middle click stays a pty event.
  if (e.button !== 0 && e.button !== 2) return null;
  if (opts.isMac ? e.altKey : e.shiftKey) return null;

  const init: MouseEventInit = {
    bubbles: e.bubbles,
    cancelable: e.cancelable,
    composed: e.composed,
    view: e.view,
    detail: e.detail,
    screenX: e.screenX,
    screenY: e.screenY,
    clientX: e.clientX,
    clientY: e.clientY,
    ctrlKey: e.ctrlKey,
    // Option on macOS is only a "force selection" key once
    // `macOptionClickForcesSelection` is set; otherwise it means column select.
    altKey: opts.isMac ? true : e.altKey,
    shiftKey: opts.isMac ? e.shiftKey : true,
    metaKey: e.metaKey,
    button: e.button,
    buttons: e.buttons,
    relatedTarget: e.relatedTarget,
  };
  const clone = new MouseEvent(e.type, init);
  forced.add(clone);
  return clone;
}

/**
 * #788: should a `mousemove` over the pane be stopped before xterm.js sees it?
 *
 * With all-motion tracking (DECSET 1003, what tmux mouse mode requests) xterm
 * reports every pointer move — button held or not — to the pty, and its
 * SelectionService clears the selection on *any* user input, mouse reports
 * included. So the first pixel of pointer travel after releasing a drag wipes
 * the selection #772 made possible, and Ctrl+C is back to SIGINT. Swallow
 * buttonless motion while a selection exists: tmux does nothing useful with a
 * hover, and drags (`buttons !== 0`), clicks and the wheel keep flowing.
 */
export function swallowsMotionReport(
  e: Pick<MouseEvent, "type" | "buttons">,
  opts: { hasSelection: boolean; mouseTrackingActive: boolean },
): boolean {
  if (e.type !== "mousemove") return false;
  if (!opts.mouseTrackingActive) return false;
  if (!opts.hasSelection) return false;
  return e.buttons === 0;
}

/** #1046: Claude Code's answer bullet (`● `, `⏺ ` on macOS) at column 0. */
const ANSWER_BULLET = /^[●⏺] /;

/**
 * #1046: the text a copy puts on the clipboard. Claude Code draws its answers
 * with a two-column margin, and the terminal copies the screen as is: a
 * command copied from an agent's answer pasted into a shell with that margin.
 * Remove the indentation every non-blank line shares (a single line loses its
 * leading spaces, a block keeps its relative indentation) and the trailing
 * whitespace of each line. Blank lines stay, empty.
 *
 * The first line needs care, because the selection decides how much of its
 * margin it carries:
 * - `startColumn`: the selection starts at this 0-based column, typically on
 *   the command's first character, after the margin. The first line then
 *   arrives without the columns before it, so its indentation counts from
 *   `startColumn`: it takes part in the shared margin like the other lines,
 *   and a block selected from its first character keeps its relative
 *   indentation. The first line loses only the margin columns it contains.
 * - From column 0, an answer's first line starts with Claude Code's bullet
 *   instead of spaces: the bullet and its space are that line's margin.
 */
export function cleanCopiedText(text: string, opts: { startColumn?: number } = {}): string {
  const lines = text.split(/\r?\n/).map((line) => line.replace(/[ \t]+$/, ""));
  const startColumn = opts.startColumn ?? 0;
  if (startColumn === 0 && ANSWER_BULLET.test(lines[0])) lines[0] = "  " + lines[0].slice(2);
  const indents = lines.map((line, i) => (i === 0 ? startColumn : 0) + leadingSpaces(line));
  const nonBlankIndents = indents.filter((_, i) => lines[i].length > 0);
  const margin = nonBlankIndents.length > 0 ? Math.min(...nonBlankIndents) : 0;
  // The first line's text begins at startColumn: only the margin columns past
  // it are in the string (never more than its leading spaces, by the minimum).
  return lines.map((line, i) => line.slice(i === 0 ? Math.max(0, margin - startColumn) : margin)).join("\n");
}

function leadingSpaces(line: string): number {
  return line.length - line.replace(/^ +/, "").length;
}

/**
 * #1046: the cleaned text of the terminal's current selection, the same on
 * every copy path (shortcut, Copy button, native `copy` event). xterm's
 * selection columns are 0-based (its typings say 1-based, its code does not),
 * so `start.x` is the column the first line's selected text starts at.
 */
export function selectedText(term: Pick<Terminal, "getSelection" | "getSelectionPosition">): string {
  const startColumn = term.getSelectionPosition()?.start.x ?? 0;
  return cleanCopiedText(term.getSelection(), { startColumn });
}

export type ClipboardKeyAction = "copy" | "paste" | "pass";

/**
 * What a keydown in the pane should do before xterm.js sees it.
 *
 * - Ctrl+C / Cmd+C **with a selection** copies it. The caller writes the
 *   selection itself (#1046): on macOS, Cmd+C reaches the page's `copy` event
 *   through the Edit menu, after the selection is already gone. Without a
 *   selection Ctrl+C stays SIGINT.
 * - Ctrl+V / Cmd+V pastes the same way Ctrl+Shift+V already does. xterm.js
 *   otherwise sends `^V` to the pty, which Claude Code reads as "paste image".
 *   The browser's `paste` event then carries it: a pasted file (an image)
 *   opens the node's import (`pastedFiles`), text goes to xterm.
 * - Ctrl+Shift+C/V keep xterm's own handling; everything else passes.
 *
 * Paste rides the native `paste` event, which works over plain http; copy goes
 * through `copyToClipboard`, whose `execCommand` fallback does too.
 */
export function clipboardKeyAction(
  ev: Pick<KeyboardEvent, "type" | "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">,
  opts: { hasSelection: boolean; isMac: boolean },
): ClipboardKeyAction {
  if (ev.type !== "keydown") return "pass";
  const mod = opts.isMac ? ev.metaKey && !ev.ctrlKey : ev.ctrlKey && !ev.metaKey;
  if (!mod || ev.altKey || ev.shiftKey) return "pass";
  const key = ev.key.toLowerCase();
  if (key === "c") return opts.hasSelection ? "copy" : "pass";
  if (key === "v") return "paste";
  return "pass";
}

/**
 * CORE-280: the files a `paste` event carries (a screenshot, a copied image),
 * `[]` for a text paste. Empty untyped entries are skipped, as the New Run
 * attachments do (`useAttachments`). An
 * image copied with text (a browser's "Copy image") counts as an image.
 */
export function pastedFiles(data: Pick<DataTransfer, "files"> | null): File[] {
  if (!data) return [];
  return Array.from(data.files ?? []).filter((f) => f.size > 0 || f.type !== "");
}
