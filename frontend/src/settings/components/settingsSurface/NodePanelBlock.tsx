import { MessagesSquare, SquareTerminal } from "lucide-react";
import { useNodePanelMode } from "../../../hooks/useNodePanelMode";
import type { NodePanelMode } from "../../../lib/appearance";
import { Segmented } from "../../../shared/ui/kit";
import AppearanceBlock from "./AppearanceBlock";
import NodePanelPreview from "./NodePanelPreview";
import { SettingRow } from "./fields";

/**
 * The Node panel block of Settings › Appearance › Appearance (CORE-363): which
 * mode a node's panel opens on — the Conversation or the Terminal (the
 * default). The same choice as the panel's own tabs; beside it, the panel on a
 * sample node in that mode.
 */
export default function NodePanelBlock() {
  const { mode, setMode } = useNodePanelMode();
  return (
    <AppearanceBlock
      id="node-panel"
      title="Node panel"
      alwaysShown="Header, banners, I/O and Transcript tabs, Approve"
      preview={<NodePanelPreview mode={mode} />}
    >
      <SettingRow
        label="Opens on"
        help="What a node's panel opens on: its conversation with the agent, or its terminal. A script node always shows its terminal"
        keywords="conversation terminal transcript session mode chat"
        changed={mode === "conversation" ? { default: "Terminal" } : undefined}
        testId="setting-row-node-panel"
      >
        <Segmented<NodePanelMode>
          label="Opens on"
          size="sm"
          value={mode}
          onChange={setMode}
          items={[
            { value: "terminal", label: "Terminal", icon: SquareTerminal },
            { value: "conversation", label: "Conversation", icon: MessagesSquare },
          ]}
        />
      </SettingRow>
    </AppearanceBlock>
  );
}
