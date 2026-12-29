import { useCallback, useMemo, useState } from "react";
import { useResizableLayout, type Layout } from "../hooks/useResizableLayout";
import { useTerminalOverlayOpen } from "../session/store/terminalOverlayStore";
import { CANVAS_MIN_PCT, defaultPaneSizes, PANE_BOUNDS, RAIL_PX, restorePaneSizes } from "../lib/paneSizes";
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
/** The width, in CSS px, of the panel group the stored layout is in shares of. */
const WIDTH_KEY = "pdo.layout.run.width";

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
 * scale): the layout is saved with the width of its group. `rails` is how many
 * rails stand beside the group: they narrow it, the window unchanged (CORE-697).
 */
export function useShellLayout(rightPaneCollapsed: boolean, leftPaneCollapsed: boolean, rails: number) {
  const groupWidth = useCallback(() => cssViewport().width - rails * RAIL_PX, [rails]);
  const [width] = useState(groupWidth);
  const [defaultSizes] = useState(() => defaultPaneSizes(width));
  const [restore] = useState(
    () => (stored: Layout) =>
      restorePaneSizes({ left: stored.left, center: stored.center, right: stored.right }, savedWidth(), width),
  );
  const stored = useResizableLayout("run", PANEL_IDS, defaultSizes, {
    collapsible: COLLAPSIBLE,
    restore,
    groupWidth,
  });
  const { onLayoutChanged: save, persistedWidth } = stored;
  const onLayoutChanged = useCallback(
    (next: Layout) => {
      save(next);
      try {
        localStorage.setItem(WIDTH_KEY, String(persistedWidth()));
      } catch {
        // A disabled store: the layout lasts the session.
      }
    },
    [save, persistedWidth],
  );
  // Until a layout changes, the library reads the default again when a pane collapses, as
  // shares of the group as it is then: a rail has narrowed it, the side panels keep their pixels.
  const { defaultLayout: opened } = stored;
  const defaultLayout = useMemo((): Layout => {
    const now = groupWidth();
    if (now === width) return opened;
    return restorePaneSizes({ left: opened.left, center: opened.center, right: opened.right }, width, now);
  }, [opened, width, groupWidth]);
  const layout = { ...stored, defaultLayout, onLayoutChanged };
  const rightPane = useCollapsiblePane("right", rightPaneCollapsed, layout.persistedSize, defaultSizes.right);
  const leftPane = useCollapsiblePane("left", leftPaneCollapsed, layout.persistedSize, defaultSizes.left);
  const frozen = useTerminalOverlayOpen();
  const bounds = (side: "left" | "right") => ({
    defaultSize: opened[side],
    minSize: `${PANE_BOUNDS[side].min}px`,
    maxSize: `${PANE_BOUNDS[side].max}px`,
    // A wider window, a rail or another UI scale widens the canvas, not the side panels.
    groupResizeBehavior: "preserve-pixel-size" as const,
  });
  // The canvas stops a drag at the floor a restore gives it: a reload shows what was dragged.
  const center = { defaultSize: opened.center, minSize: `${CANVAS_MIN_PCT}%` };
  return { layout, rightPane, leftPane, frozen, left: bounds("left"), center, right: bounds("right") };
}
