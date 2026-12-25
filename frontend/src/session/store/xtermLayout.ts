import type { Terminal } from "@xterm/xterm";
import type { FitAddon } from "@xterm/addon-fit";
import { uiZoom } from "../../lib/uiScale";
import type { ProbedSocket } from "../../shared/http/probedSocket";
import { resizeAvoidingAltBufferCorruption, type Dimensions } from "../model/altBufferResize";
import { withMinRows } from "../model/minRows";
import { MIN_SPECTATOR_FONT_SIZE, spectatorFontSize } from "../model/spectatorFit";
import { sendResize } from "../model/terminalPane";
import type { TerminalRole } from "../model/terminalRole";

/**
 * The size of a terminal's grid in its `container`, on screen and on its PTY.
 *
 * #867: pilot and solo fit their own area at the normal font. A spectator takes
 * the pilot's exact grid — and tells its own PTY so, which is what removes
 * tmux's cropping and dots — with the font shrunk to fit, down to the floor;
 * below it the area scrolls.
 *
 * Never fewer than `minRows` rows: an area too short for them scrolls, and
 * shows the last ones, where an agent draws its input box. What is on screen
 * squeezes the area, not the agent's window, which the daemon reads and types
 * into.
 */
export function wireLayout({
  term,
  fitAddon,
  container,
  role,
  normalFont,
  minRows,
  socket,
}: {
  term: Terminal;
  fitAddon: FitAddon;
  container: HTMLElement;
  role: () => TerminalRole;
  normalFont: () => number;
  minRows: () => number;
  socket: () => ProbedSocket | null;
}): { layout: () => void; dimensions: () => Dimensions | undefined } {
  const dimensions = () => withMinRows(fitAddon.proposeDimensions(), minRows());

  // #771: a live pane in the alternate screen may be in the state xterm's
  // resize corrupts (see `altBufferResize.ts`); the helper resets it first and
  // runs the resize once xterm has processed the reset. A frozen pane has no
  // alternate screen to reset, and nothing to redraw it — plain fit.
  const layout = () => {
    const current = role();
    if (current.role === "spectator") {
      const pilot = current.pilot;
      container.style.overflowY = "";
      if (term.element) term.element.style.overflow = "";
      term.options.fontSize = spectatorFontSize(
        pilot,
        (candidate) => {
          term.options.fontSize = candidate;
          return fitAddon.proposeDimensions();
        },
        normalFont(),
        MIN_SPECTATOR_FONT_SIZE * uiZoom(),
      );
      resizeAvoidingAltBufferCorruption(term, pilot, () => {
        term.resize(pilot.cols, pilot.rows);
        const ws = socket();
        if (ws) sendResize(ws, pilot);
      });
      return;
    }
    if (term.options && term.options.fontSize !== normalFont()) {
      term.options.fontSize = normalFont();
    }
    const apply = () => {
      const fitted = fitAddon.proposeDimensions();
      const grid = withMinRows(fitted, minRows());
      const scrolls = !!grid && !!fitted && grid.rows > fitted.rows;
      container.style.overflowY = scrolls ? "auto" : "";
      // xterm leaves its hidden textarea where the cursor was: past a grid that
      // shrank, it would stretch what scrolls with emptiness.
      if (term.element) term.element.style.overflow = scrolls ? "clip" : "";
      if (scrolls) {
        term.resize(grid.cols, grid.rows);
        container.scrollTop = container.scrollHeight;
      } else {
        fitAddon.fit();
      }
      const ws = socket();
      if (ws) sendResize(ws, grid);
    };
    if (!socket()) {
      apply();
      return;
    }
    resizeAvoidingAltBufferCorruption(term, dimensions(), apply);
  };

  return { layout, dimensions };
}
