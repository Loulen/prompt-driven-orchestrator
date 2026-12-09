import { MessagesSquare, SquareTerminal } from "lucide-react";
import { Tabs } from "../../../../shared/ui/kit";
import type { NodePanelMode } from "../../../../lib/appearance";
import { armTerminalFocusOnMouse } from "../../../../session/model/terminalFocusIntent";

/**
 * The `Terminal | Conversation` tabs at the head of a node's session zone
 * (CONTEXT.md « Mode Conversation »), icons only, each named in its
 * tooltip. A refused Conversation stays, greyed,
 * its tooltip saying why (ADR-0099).
 */
export default function SessionViewSwitch({
  mode,
  onChange,
  refusal,
}: {
  mode: NodePanelMode;
  onChange: (mode: NodePanelMode) => void;
  /** Why this node has no Conversation, or `null`. */
  refusal: string | null;
}) {
  return (
    <div className="ri-session-tabs" data-testid="session-view-switch" data-mode={mode}>
      <Tabs<NodePanelMode>
        label="Session view"
        value={mode}
        onChange={(next, click) => {
          // CORE-494: the Terminal tab clicked with the mouse focuses the terminal it shows.
          if (next === "terminal" && click) armTerminalFocusOnMouse(click);
          onChange(next);
        }}
        items={[
          { value: "terminal", label: "Terminal", icon: SquareTerminal, iconOnly: true, testId: "session-tab-terminal" },
          {
            value: "conversation",
            label: "Conversation",
            icon: MessagesSquare,
            iconOnly: true,
            testId: "session-tab-conversation",
            disabledReason: refusal ?? undefined,
          },
        ]}
      />
    </div>
  );
}
