import "../../../run/components/inspector.css";
import "../../../run/components/chat/chatMode.css";
import { ThreadRow } from "../../../run/components/nodeDetail/conversation/ConversationView";
import { SectionSeparator } from "../../../run/components/chat/NodeSection";
import type { ThreadItem } from "../../../run/model/conversation";
import type { ThreadSection } from "../../../run/model/threadSections";

const SECTION: ThreadSection = {
  key: "reviewer/1",
  nodeId: "reviewer",
  name: "Reviewer",
  nodeType: "agent",
  iter: 1,
  status: "completed",
  startedAt: "2026-01-01T12:08:00Z",
  completedAt: "2026-01-01T12:12:00Z",
  interactive: true,
  live: false,
};
const BRIEF: ThreadItem = { kind: "brief", key: "b", index: 0, text: "" };
const MESSAGE: ThreadItem = {
  kind: "message",
  key: "m",
  index: 1,
  from: "agent",
  text: "I am the Reviewer. I read the Analyst's comparison.",
};

/**
 * The preview of the Chat mode block: one section of the thread on a sample
 * node, its separator (the thread's own), the brief when it is shown, a
 * message. Inert.
 */
export default function ChatModePreview({ brief }: { brief: boolean }) {
  return (
    <figure className="set-preview" data-testid="appearance-preview-chat-mode" data-brief={brief || undefined} data-sample>
      <div className="set-preview__panel chat-preview" inert>
        <SectionSeparator section={SECTION} runStatus="completed" />
        <div className="ri-cv__list">
          {brief && <ThreadRow item={BRIEF} runId="" nodeId="" iter={1} live={false} />}
          <ThreadRow item={MESSAGE} runId="" nodeId="" iter={1} live={false} />
        </div>
      </div>
      <figcaption className="set-preview__caption">A section of the thread</figcaption>
    </figure>
  );
}
