import { useChatBrief } from "../../../hooks/useChatBrief";
import { brandName } from "../../../shared/ui/brand/brand";
import AppearanceBlock from "./AppearanceBlock";
import ChatModePreview from "./ChatModePreview";
import { SwitchRow } from "./fields";

/**
 * The Chat mode block of Settings › Appearance › Appearance (CORE-489): whether
 * the thread shows the brief given to each node, hidden by default. Beside it,
 * a section of the thread on a sample node.
 */
export default function ChatModeBlock() {
  const { shown, setShown } = useChatBrief();
  return (
    <AppearanceBlock
      id="chat-mode"
      title="Chat mode"
      alwaysShown="one section per node, its separator, the components"
      preview={<ChatModePreview brief={shown} />}
    >
      <SwitchRow
        label="Show the brief in the thread"
        help={`The instructions ${brandName()} gave each node, folded on a line under its separator`}
        keywords="chat brief prompt instructions thread conversation section"
        changed={shown ? { default: "Hidden" } : undefined}
        testId="setting-row-chat-brief"
        checked={shown}
        onChange={setShown}
      />
    </AppearanceBlock>
  );
}
