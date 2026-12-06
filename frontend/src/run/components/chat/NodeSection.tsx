import { useMemo } from "react";
import { StatusIcon } from "../../../shared/ui/kit";
import type { NodeState } from "../../../shared/generated/NodeState";
import { threadItems } from "../../model/conversation";
import { olderRemaining } from "../../model/transcript";
import { useTranscript } from "../../store/useTranscript";
import { STATUS_LABELS } from "../nodeDetail/labels";
import { ThreadRow } from "../nodeDetail/conversation/ConversationView";

/** The latest items of a parallel node shown in the thread; the rest is one click away (its Path card). */
const SHOWN_ITEMS = 8;

/**
 * A node that runs alongside the current one (CORE-464, CONTEXT.md « Fil »):
 * its latest messages inside the current node's thread, under a separator with
 * its status and name, its bubbles tinted by `tone` (the status tokens). It is
 * read here; to answer it, pick it in the recipient selector; to read it whole,
 * pick it in the Path.
 */
export default function NodeSection({
  runId,
  node,
  name,
  tone,
  onOpen,
}: {
  runId: string;
  node: NodeState;
  name: string;
  /** Index of the tint (`nodeTone`). */
  tone: number;
  /** « Open this node »: its Path card's click. */
  onOpen: (nodeId: string) => void;
}) {
  const { view } = useTranscript(runId, node.node_id, node.iter, true, "newest-first");
  const older = olderRemaining(view);
  const items = useMemo(
    () => threadItems(view.entries, older === 0).slice(-SHOWN_ITEMS),
    [view.entries, older],
  );
  return (
    <section
      className="chat-node"
      data-tone={tone}
      data-testid="chat-node-section"
      data-node={node.node_id}
    >
      <button
        type="button"
        className="chat-node__sep"
        title={`Open ${name}`}
        onClick={() => onOpen(node.node_id)}
        data-testid="chat-node-separator"
      >
        <StatusIcon kind="node" status={node.status} title={STATUS_LABELS[node.status]} />
        <span className="chat-node__name">{name}</span>
        <span className="chat-node__state">{STATUS_LABELS[node.status]}</span>
      </button>
      {items.map((item) => (
        <ThreadRow
          key={item.key}
          item={item}
          runId={runId}
          nodeId={node.node_id}
          iter={node.iter}
          live
          node={node}
        />
      ))}
    </section>
  );
}
