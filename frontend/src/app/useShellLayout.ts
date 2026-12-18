import { useCallback, useState } from "react";
import { useResizableLayout, type Layout } from "../hooks/useResizableLayout";
import { useTerminalOverlayOpen } from "../session/store/terminalOverlayStore";
import { CANVAS_MIN_PCT, defaultPaneSizes, PANE_BOUNDS, restorePaneSizes } from "../lib/paneSizes";
import { cssViewport } from "../shared/ui/zoom";
import { useCollapsiblePane } from "./useCollapsiblePane";

const PANEL_IDS = ["left", "center", "right"];
/**
 * #949: the right pane collapses on its own; CORE-481: the person collapses it,
 * or the left one, to a rail. The canvas takes their width meanwhile.
 */
const COLLAPSIBLE = [
  { panelId: "left", absorbInto: "center" },
  { panelId: "right", absorbInto: "center" },
];
/** The width, in CSS px, of the window the stored layout was saved in. */
const WIDTH_KEY = "pdo.layout.run.width";

const viewportWidth = () => cssViewport().width;

function savedWidth(): number | null {
  try {
    const width = Number(localStorage.getItem(WIDTH_KEY));
    return width > 0 ? width : null;
  } catch {
    return null;
  }
}

/**
 * The three panes of the Workbench: their persisted layout, the bounds of the
 * two side panels in pixels, the inspector that collapses when empty (#949),
 * the side panels the person collapses to a rail (CORE-481),
 * and whether an enlarged node terminal freezes the resizing (#44). The left
 * panel and the inspector open at a width in pixels, whatever the window, and
 * keep their pixels when the window or the UI scale changes (read at the UI
 * scale): the layout is saved with the width of its window.
 */
export function useShellLayout(rightPaneCollapsed: boolean, leftPaneCollapsed = false) {
  const [width] = useState(() => cssViewport().width);
  const [defaultSizes] = useState(() => defaultPaneSizes(width));
  const [restore] = useState(
    () => (stored: Layout) =>
      restorePaneSizes({ left: stored.left, center: stored.center, right: stored.right }, savedWidth(), width),
  );
  const stored = useResizableLayout("run", PANEL_IDS, defaultSizes, {
    collapsible: COLLAPSIBLE,
    restore,
    viewportWidth,
  });
  const save = stored.onLayoutChanged;
  const onLayoutChanged = useCallback(
    (next: Layout) => {
      save(next);
      try {
        localStorage.setItem(WIDTH_KEY, String(Math.round(cssViewport().width)));
      } catch {
        // A disabled store: the layout lasts the session.
      }
    },
    [save],
  );
  const layout = { ...stored, onLayoutChanged };
  const rightPane = useCollapsiblePane("right", rightPaneCollapsed, layout.persistedSize, defaultSizes.right);
  const leftPane = useCollapsiblePane("left", leftPaneCollapsed, layout.persistedSize, defaultSizes.left);
  const frozen = useTerminalOverlayOpen();
  const bounds = (side: "left" | "right") => ({
    defaultSize: layout.defaultLayout[side],
    minSize: `${PANE_BOUNDS[side].min}px`,
    maxSize: `${PANE_BOUNDS[side].max}px`,
    // A wider window or another UI scale widens the canvas, not the side panels.
    groupResizeBehavior: "preserve-pixel-size" as const,
  });
  // The canvas stops a drag at the floor a restore gives it: a reload shows what was dragged.
  const center = { defaultSize: layout.defaultLayout.center, minSize: `${CANVAS_MIN_PCT}%` };
  return { layout, rightPane, leftPane, frozen, left: bounds("left"), center, right: bounds("right") };
}
