import "../../../run/components/inspector.css";
import type { NodePanelMode } from "../../../lib/appearance";
import SessionViewSwitch from "../../../run/components/nodeDetail/conversation/SessionViewSwitch";
import { ThreadRow } from "../../../run/components/nodeDetail/conversation/ConversationView";
import type { ThreadItem } from "../../../run/model/conversation";

const nothing = () => {};

/** A sample thread: the brief, the calls the agent made, what it said, a person's answer. */
const SAMPLE_THREAD: ThreadItem[] = [
  { kind: "brief", key: "b", index: 0, text: "" },
  {
    kind: "activity",
    key: "a",
    index: 1,
    tools: [
      { kind: "tool", index: 1, name: "Read", summary: "src/panel.tsx", status: "ok" },
      { kind: "tool", index: 2, name: "Bash", summary: "npm test", status: "ok" },
    ],
  },
  { kind: "message", key: "m3", index: 3, from: "agent", text: "The panel reads the transcript. Shall I add the tabs?" },
  { kind: "message", key: "m4", index: 4, from: "human", text: "Yes, go ahead." },
];

const SAMPLE_TERMINAL = ["> Shall I add the tabs?", "", "  Yes, go ahead.", "", "● Edit(src/panel.tsx)", "  ⎿  Updated with 12 additions"];

/**
 * The preview of the Node panel block: a node's session zone on a sample agent
 * node, in the mode chosen — its thread, or its terminal. Inert.
 */
export default function NodePanelPreview({ mode }: { mode: NodePanelMode }) {
  return (
    <figure className="set-preview" data-testid="appearance-preview-node-panel" data-mode={mode} data-sample>
      <div className="set-preview__panel" inert>
        <SessionViewSwitch mode={mode} onChange={nothing} refusal={null} />
        {mode === "conversation" ? (
          <div className="ri-cv__list">
            {SAMPLE_THREAD.map((item) => (
              <ThreadRow key={item.key} item={item} runId="" nodeId="" iter={1} live={false} />
            ))}
          </div>
        ) : (
          <pre className="set-preview__term">{SAMPLE_TERMINAL.join("\n")}</pre>
        )}
      </div>
      <figcaption className="set-preview__caption">Sample agent node</figcaption>
    </figure>
  );
}
