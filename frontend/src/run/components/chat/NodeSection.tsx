import { useEffect, useMemo } from "react";
import { StatusIcon } from "../../../shared/ui/kit";
import type { NodeState } from "../../../shared/generated/NodeState";
import { formAnswered, threadItems, type ThreadItem } from "../../model/conversation";
import { olderRemaining } from "../../model/transcript";
import { useTranscript } from "../../store/useTranscript";
import { STATUS_LABELS } from "../nodeDetail/labels";
import { ThreadRow } from "../nodeDetail/conversation/ConversationView";
import { InjectedReplyContext, type InjectedReply } from "./injected/replyContext";

const NO_REPLY: InjectedReply = { answered: false };

/**
 * Reads the Transcript of a node running alongside the current one (its last
 * page) and hands its rows to the thread, which slots them in at their time
 * (CORE-482); the whole of it is one click away (its label, its Path card).
 * Draws nothing.
 */
export function NodeFeedSource({
  runId,
  node,
  onItems,
}: {
  runId: string;
  node: NodeState;
  onItems: (nodeId: string, items: ThreadItem[]) => void;
}) {
  const { view } = useTranscript(runId, node.node_id, node.iter, true, "newest-first");
  const older = olderRemaining(view);
  const items = useMemo(
    // The brief is PDO's prompt to that node: not part of the conversation shown here.
    () => threadItems(view.entries, older === 0).filter((i) => i.kind !== "brief"),
    [view.entries, older],
  );
  useEffect(() => onItems(node.node_id, items), [node.node_id, items, onItems]);
  return null;
}

/**
 * A run of rows of a node that runs alongside the current one (CORE-464,
 * CONTEXT.md « Fil »), slotted in the current node's thread at its time
 * (CORE-482): a label with the node's colour, status and name, then its
 * bubbles tinted by `tone`. It is read here; to answer it, pick it in the
 * recipient selector; to read it whole, click its label or its Path card.
 */
export default function NodeSection({
  runId,
  node,
  name,
  tone,
  items,
  onOpen,
}: {
  runId: string;
  node: NodeState;
  name: string;
  /** Index of the tint (`nodeTone`). */
  tone: number;
  items: readonly ThreadItem[];
  /** « Open this node »: its Path card's click. */
  onOpen: (nodeId: string) => void;
}) {
  return (
    <section className="chat-node" data-tone={tone} data-testid="chat-node-section" data-node={node.node_id}>
      <button
        type="button"
        className="chat-node__sep"
        title={`Open ${name}`}
        onClick={() => onOpen(node.node_id)}
        data-testid="chat-node-separator"
      >
        <span className="chat-node__dot" aria-hidden />
        <StatusIcon kind="node" status={node.status} title={STATUS_LABELS[node.status]} />
        <span className="chat-node__name">{name}</span>
      </button>
      {/* Read like the current node's rows (one-line actions, components in their frame); a form
          here does not answer: the thread's Réponse goes to the current node. */}
      <InjectedReplyContext.Provider value={NO_REPLY}>
        {items.map((item, at) => (
          <ThreadRow
            key={item.key}
            item={item}
            runId={runId}
            nodeId={node.node_id}
            iter={node.iter}
            live
            node={node}
            injected
            formAnswered={item.kind === "message" && item.from === "agent" && formAnswered(items, at)}
          />
        ))}
      </InjectedReplyContext.Provider>
    </section>
  );
}
