import type { ReactNode } from "react";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "../shared/ui/resizable";
import { useShellLayout } from "./useShellLayout";
import type { useWorkbenchPanels } from "./useWorkbenchPanels";

/**
 * The three panes of the Mode Canvas, resizable: the left panel, the centre,
 * the right pane. A side pane the person collapsed (CORE-481) leaves its rail
 * beside the group; the right pane also collapses when it has nothing to show
 * (#949). Neither shows a handle while collapsed.
 */
export default function Workbench({
  panels,
  left,
  center,
  right,
}: {
  panels: ReturnType<typeof useWorkbenchPanels>;
  left: ReactNode;
  center: ReactNode;
  right: ReactNode;
}) {
  const { layout, rightPane, leftPane, frozen, ...bounds } = useShellLayout(
    panels.rightCollapsed,
    panels.leftCollapsed,
    [panels.leftRail, panels.rightRail].filter(Boolean).length,
  );
  return (
    <div className="sh-workbench">
      {panels.leftRail}
      <ResizablePanelGroup
        orientation="horizontal"
        defaultLayout={layout.defaultLayout}
        onLayoutChanged={layout.onLayoutChanged}
        // #44: no resizing under an enlarged node terminal.
        disabled={frozen}
      >
        <ResizablePanel
          {...bounds.left}
          collapsible={leftPane.collapsible}
          panelRef={leftPane.panelRef}
          id="left"
          data-collapsed={panels.leftCollapsed || undefined}
        >
          {left}
        </ResizablePanel>
        <ResizableHandle
          id="left-pane-handle"
          disabled={panels.leftCollapsed}
          className={panels.leftCollapsed ? "invisible" : undefined}
        />

        <ResizablePanel {...bounds.center} id="center">
          {center}
        </ResizablePanel>

        {/* #949: no handle while collapsed — the pane cannot be dragged out.
            `invisible`, not `hidden`: a display:none separator has an empty
            rect, which breaks the library's hit regions for the OTHER handle. */}
        <ResizableHandle
          id="right-pane-handle"
          disabled={panels.rightCollapsed}
          className={panels.rightCollapsed ? "invisible" : undefined}
        />

        <ResizablePanel
          {...bounds.right}
          collapsible={rightPane.collapsible}
          panelRef={rightPane.panelRef}
          id="right"
          data-collapsed={panels.rightCollapsed || undefined}
        >
          {right}
        </ResizablePanel>
      </ResizablePanelGroup>
      {panels.rightRail}
    </div>
  );
}
