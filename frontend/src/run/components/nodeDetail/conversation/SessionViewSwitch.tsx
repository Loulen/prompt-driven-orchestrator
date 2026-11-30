import { MessagesSquare, SquareTerminal } from "lucide-react";
import { Tabs } from "../../../../shared/ui/kit";
import type { NodePanelMode } from "../../../../lib/appearance";

/**
 * The `Conversation | Terminal` tabs at the head of a node's session zone
 * (CONTEXT.md « Mode Conversation »). A refused Conversation stays, greyed,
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
        onChange={onChange}
        items={[
          {
            value: "conversation",
            label: "Conversation",
            icon: MessagesSquare,
            testId: "session-tab-conversation",
            disabledReason: refusal ?? undefined,
          },
          { value: "terminal", label: "Terminal", icon: SquareTerminal, testId: "session-tab-terminal" },
        ]}
      />
    </div>
  );
}
