import RightPane, { type RightPaneProps } from "../app/RightPane";
import { useSelectedRunGestures } from "../run/store/gestureRightsStore";
import { useTerminalOverlayOpen } from "../session/store/terminalOverlayStore";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import type { RunState } from "../shared/generated/RunState";
import { useAgrandirShortcut } from "../shared/lib/agrandirShortcut";
import Toaster from "../shared/ui/Toaster";

/** The app around the right pane: it holds the event stream and the Agrandir shortcut, asks the rights of the Run on screen, and stops resizing its panels under an enlarged terminal. */
export default function NodePanelHost({ run, props }: { run: RunState; props: Partial<RightPaneProps> | null }) {
  useDaemonSocket();
  useSelectedRunGestures(run);
  useAgrandirShortcut();
  const pane = { paneOwner: "run", selectedRun: run, selectedNodeId: "impl", runNode: null, isArchived: run.status === "archived", ...props } as unknown as RightPaneProps;
  return (
    <div data-testid="app" data-panels={useTerminalOverlayOpen() ? "locked" : "free"}>
      {props && <RightPane {...pane} />}
      <Toaster />
    </div>
  );
}
