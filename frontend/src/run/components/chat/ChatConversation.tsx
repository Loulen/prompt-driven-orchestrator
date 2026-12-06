import { useCallback, useMemo, useRef, useState } from "react";
import { ApiError, apiErrorMessage } from "../../../shared/http/client";
import { replyToNode } from "../../../session/api/sessions";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { interruptNode } from "../../../session/api/interrupt";
import { agentWorking, chatApproveShown, producedFiles } from "../../model/chatWork";
import { approveShown } from "../../model/approve";
import { proposedAnswers, replyAwaited, replyOffered } from "../../model/reply";
import { useNodeGestureRefusals } from "../../store/useNodeGestureRefusals";
import { useNodeRun } from "../../store/useNodeRun";
import ApproveButton from "../nodeDetail/ApproveButton";
import ConversationView from "../nodeDetail/conversation/ConversationView";
import ReplyBox from "../nodeDetail/conversation/ReplyBox";
import MarkdownArtifactModal, { type ArtifactSource } from "../MarkdownArtifactModal";
import { InjectedReplyContext, type InjectedReply } from "./injected/replyContext";
import LivePreview from "./LivePreview";
import WorkingBar from "./WorkingBar";

/**
 * The thread of the current node and what the Mode Chat lets a person do in it
 * (CORE-462): while the agent works, the « is working… » line with Interrupt;
 * its live artifacts as previews with Expand; Approve on an interactive node;
 * the Réponse box with the options of a declared wait. The gestures are the
 * ones of the Mode Canvas (`useNodeRun`, the Rights asked once for the Run);
 * Retry, Start, Restart and Stop are not here.
 */
export default function ChatConversation({
  run,
  node,
  nodeName,
  isScript,
  onOpenCanvas,
}: {
  run: RunState;
  node: NodeState;
  nodeName: string;
  isScript: boolean;
  onOpenCanvas: () => void;
}) {
  const nodeId = node.node_id;
  const iter = node.iter;
  const isArchived = run.status === "archived";
  const live = !isArchived && (node.status === "running" || node.status === "awaiting_user");
  const gestures = useNodeRun(run.run_id, node, iter, { isArchived, nodeName });
  const refused = useNodeGestureRefusals(run.run_id, nodeId);
  const working = agentWorking(node, iter, live);

  const [interrupting, setInterrupting] = useState(false);
  const [interruptRefusal, setInterruptRefusal] = useState<string | null>(null);
  const interruptBusy = useRef(false);
  const interrupt = useCallback(async () => {
    if (interruptBusy.current) return;
    interruptBusy.current = true;
    setInterrupting(true);
    setInterruptRefusal(null);
    const outcome = await interruptNode(run.run_id, nodeId, iter);
    if (outcome.kind !== "sent") setInterruptRefusal(outcome.message);
    interruptBusy.current = false;
    setInterrupting(false);
  }, [run.run_id, nodeId, iter]);

  const [expanded, setExpanded] = useState<LiveArtifactIO | null>(null);
  const expandedSource = useMemo<ArtifactSource | null>(
    () => (expanded ? { kind: "static", files: producedFiles(expanded) } : null),
    [expanded],
  );
  const closeExpanded = useCallback(() => setExpanded(null), []);
  const previews = gestures.live.filter((artifact) => producedFiles(artifact).length > 0);

  const iteration = node.iterations?.find((i) => i.iter === iter);
  const runStatus: RunStatus = isArchived ? "archived" : run.status;
  const showApprove = chatApproveShown(iteration) && approveShown(node, iter, runStatus);
  const offered = replyOffered({ node, iter, live, isScript });

  // A form of the thread answers through the same Réponse as the box below it.
  const sendForm = useCallback(
    async (text: string): Promise<string | null> => {
      try {
        const replied = await replyToNode(run.run_id, nodeId, iter, text);
        return replied ? null : "The reply was not sent";
      } catch (cause) {
        if (cause instanceof ApiError) return apiErrorMessage(cause.body, cause.message);
        return cause instanceof Error ? cause.message : "The reply was not sent";
      }
    },
    [run.run_id, nodeId, iter],
  );
  const injectedReply = useMemo<InjectedReply>(() => ({ send: offered ? sendForm : undefined, answered: false }), [offered, sendForm]);

  return (
    <>
      <div className="chat-page__body">
        <InjectedReplyContext.Provider value={injectedReply}>
        <ConversationView
          runId={run.run_id}
          node={node}
          iter={iter}
          live={live}
          onUnreadable={() => {}}
          onOpenTerminal={onOpenCanvas}
          injected
          renderTail={({ action, since }) => (
            <>
              {previews.map((artifact) => (
                <LivePreview
                  key={`${artifact.declared ? "d" : "f"}:${artifact.name}`}
                  runId={run.run_id}
                  artifact={artifact}
                  onExpand={setExpanded}
                />
              ))}
              {working && (
                <WorkingBar
                  name={nodeName}
                  action={action}
                  since={since ?? node.started_at}
                  pending={interrupting}
                  refusal={interruptRefusal}
                  onInterrupt={() => void interrupt()}
                />
              )}
            </>
          )}
        />
        </InjectedReplyContext.Provider>
      </div>
      {showApprove && (
        <div className="chat-page__approve" data-testid="chat-approve-row">
          <ApproveButton
            node={node}
            selectedIter={iter}
            runStatus={runStatus}
            outputs={gestures.outputsIter === iter ? gestures.outputs : null}
            refused={refused}
            markVerdict={gestures.markVerdict}
            releaseVerdict={gestures.releaseVerdict}
            markComplete={gestures.markComplete}
            release={gestures.releaseCompletion}
            size="md"
            testIdBase="chat-approve"
          />
        </div>
      )}
      {offered && (
        <>
          <ReplyBox
            key={`${run.run_id}/${nodeId}/${iter}`}
            runId={run.run_id}
            nodeId={nodeId}
            iter={iter}
            awaiting={replyAwaited(node)}
            proposed={proposedAnswers(node)}
          />
          <p className="chat-page__hint" data-testid="chat-reply-hint">
            Ctrl+Enter to send · Enter for a new line · to the agent
          </p>
        </>
      )}
      {expanded && expandedSource && (
        <MarkdownArtifactModal
          runId={run.run_id}
          runName={run.name || run.pipeline_name}
          portName={expanded.name}
          portType={expanded.port_type}
          source={expandedSource}
          onClose={closeExpanded}
        />
      )}
    </>
  );
}
