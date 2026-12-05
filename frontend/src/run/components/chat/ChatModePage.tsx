import type { ReactNode } from "react";
import { MessageSquare, Workflow } from "lucide-react";
import { EmptyState, IconButton, StatusIcon } from "../../../shared/ui/kit";
import type { RunState } from "../../../shared/generated/RunState";
import { chatNodeOf } from "../../model/chatNode";
import { proposedAnswers, replyAwaited, replyOffered } from "../../model/reply";
import ConversationView from "../nodeDetail/conversation/ConversationView";
import ReplyBox from "../nodeDetail/conversation/ReplyBox";
import { STATUS_LABELS } from "../nodeDetail/labels";
import "./chatMode.css";

/**
 * The Run's page in Mode Chat (CONTEXT.md « Mode Chat », CORE-461): the Runs
 * on the left (`runsPane`, the lines of the current list), the thread of the
 * current node in the centre with its Réponse box. A presentation of the
 * Sélection `run`, with the address of the Mode Canvas: the node of the
 * Sélection (`selectedNodeId`) is the one read. The Path joins on the right
 * with CORE-463. Retry, Start, Stop, the terminal and the node's settings
 * stay in the Mode Canvas, one click away (« Open the whole pipeline »).
 */
export default function ChatModePage({
  run,
  selectedNodeId,
  runsPane,
  onOpenCanvas,
}: {
  /** The Run of the Sélection once its state is loaded. */
  run: RunState | null;
  /** The node the Sélection names, if any. */
  selectedNodeId: string | null;
  /** The list of the Runs (the left zone). */
  runsPane: ReactNode;
  /** « Open the whole pipeline »: the Mode Canvas, same address. */
  onOpenCanvas: () => void;
}) {
  const nodeId = run ? chatNodeOf(run, selectedNodeId) : null;
  const node = run && nodeId ? run.nodes[nodeId] : null;
  const def = run && nodeId ? run.node_defs.find((d) => d.id === nodeId) : undefined;
  const iter = node?.iter ?? 0;
  const live = !!node && run?.status !== "archived" && (node.status === "running" || node.status === "awaiting_user");
  const isScript = def?.node_type === "script";

  return (
    <div className="chat-page" data-testid="chat-page">
      <aside className="chat-page__runs" data-testid="chat-runs">
        {runsPane}
      </aside>
      <section className="chat-page__thread" aria-label="Conversation" data-testid="chat-thread">
        <header className="chat-page__head">
          {node && <StatusIcon kind="node" status={node.status} title={STATUS_LABELS[node.status]} />}
          <div className="chat-page__title">
            <span className="chat-page__node" data-testid="chat-node-name">
              {def?.name || nodeId || run?.name || "Run"}
            </span>
            {run && (
              <span className="chat-page__run" data-testid="chat-run-name">
                {run.name || run.pipeline_name}
              </span>
            )}
          </div>
          {node && <span className="chat-page__status">{STATUS_LABELS[node.status]}</span>}
          <IconButton
            icon={Workflow}
            label="Open the whole pipeline"
            onClick={onOpenCanvas}
            data-testid="chat-open-canvas"
          />
        </header>
        <div className="chat-page__body">
          {!run ? (
            <EmptyState icon={MessageSquare} layout="row">
              Loading the Run…
            </EmptyState>
          ) : !node || !nodeId ? (
            <EmptyState icon={MessageSquare} layout="row">
              This Run has no node
            </EmptyState>
          ) : isScript ? (
            <EmptyState icon={MessageSquare} layout="row">
              A script node has no conversation
            </EmptyState>
          ) : (
            <ConversationView
              runId={run.run_id}
              node={node}
              iter={iter}
              live={live}
              onUnreadable={() => {}}
              onOpenTerminal={onOpenCanvas}
            />
          )}
        </div>
        {run && node && nodeId && replyOffered({ node, iter, live, isScript }) && (
          <ReplyBox
            key={`${run.run_id}/${nodeId}/${iter}`}
            runId={run.run_id}
            nodeId={nodeId}
            iter={iter}
            awaiting={replyAwaited(node)}
            proposed={proposedAnswers(node)}
          />
        )}
      </section>
    </div>
  );
}
