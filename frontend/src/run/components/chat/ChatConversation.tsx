import { useCallback, useMemo, useRef, useState, type ReactNode } from "react";
import { ApiError, apiErrorMessage } from "../../../shared/http/client";
import { replyToNode } from "../../../session/api/sessions";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { interruptNode } from "../../../session/api/interrupt";
import { agentWorking, chatApproveShown, producedFiles } from "../../model/chatWork";
import { approveShown } from "../../model/approve";
import { proposedAnswers, replyAwaited } from "../../model/reply";
import { liveSessionNodes, nodeTone, parallelNodes, replyRecipient } from "../../model/chatNode";
import { Select } from "../../../shared/ui/kit";
import { useNarrowScreen } from "../../../hooks/usePanelCollapse";
import NodeSection, { NodeFeedSource } from "./NodeSection";
import { liveFormAnswer, type ThreadItem } from "../../model/conversation";
import type { NodeFeed } from "../../model/threadInterleave";
import { useNodeGestureRefusals } from "../../store/useNodeGestureRefusals";
import { useNodeRun } from "../../store/useNodeRun";
import ChatApprove from "./ChatApprove";
import ConversationView, { type ThreadAnchors } from "../nodeDetail/conversation/ConversationView";
import { placeLiveArtifacts } from "../../model/liveAnchor";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import ReplyBox from "../nodeDetail/conversation/ReplyBox";
import { InjectedActionsContext, type InjectedActions } from "./injected/InjectedActions";
import MarkdownArtifactModal, { type ArtifactSource } from "../MarkdownArtifactModal";
import { InjectedReplyContext, type InjectedReply } from "./injected/replyContext";
import LivePreview, { type LiveExpand } from "./LivePreview";
import ExpandedFrame from "./ExpandedFrame";
import WorkingBar from "./WorkingBar";
import InputNeededLine from "./InputNeededLine";
import { inputNeeded } from "../../model/inputNeeded";
import type { TranscriptEntry } from "../../../shared/generated/TranscriptEntry";

/**
 * The thread of the current node and what the Mode Chat lets a person do in it
 * (CORE-462): while the agent works, the « is working… » line with Interrupt;
 * its live artifacts as previews with Expand, each under the row of actions
 * that last wrote it (CORE-483); Approve on an interactive node
 * (in the head and the Path, `ChatApprove`);
 * the Réponse box with the options of a declared wait. The nodes running
 * alongside slot their rows in the thread at their time (CORE-482). The gestures are the
 * ones of the Mode Canvas (`useNodeRun`, the Rights asked once for the Run);
 * Retry, Start, Restart and Stop are not here.
 */
export default function ChatConversation({
  run,
  node,
  nodeName,
  onOpenCanvas,
  onOpenTerminal,
  onSelectNode,
}: {
  run: RunState;
  node: NodeState;
  nodeName: string;
  onOpenCanvas: () => void;
  /** The node's terminal, in the thread's place (CORE-488); the Mode Canvas when absent. */
  onOpenTerminal?: () => void;
  /** Open another node's thread (its separator's click). */
  onSelectNode: (nodeId: string) => void;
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

  // The live artifact enlarged, and the component it is when alone in its file (CORE-482).
  const [expanded, setExpanded] = useState<LiveExpand | null>(null);
  const expandedSource = useMemo<ArtifactSource | null>(
    () => (expanded ? { kind: "static", files: producedFiles(expanded.artifact) } : null),
    [expanded],
  );
  const closeExpanded = useCallback(() => setExpanded(null), []);
  const previews = useMemo(() => gestures.live.filter((artifact) => producedFiles(artifact).length > 0), [gestures.live]);
  // Each live artifact under the row of actions that last wrote it (CORE-483).
  const anchor = useCallback(
    (items: readonly ThreadItem[]): ThreadAnchors => {
      const { anchored, tail } = placeLiveArtifacts(items, previews);
      const preview = (artifact: LiveArtifactIO, writes: number) => (
        <LivePreview
          key={`${artifact.declared ? "d" : "f"}:${artifact.name}`}
          runId={run.run_id}
          artifact={artifact}
          writes={writes}
          answer={liveFormAnswer(items, artifact.updated_at)}
          onExpand={setExpanded}
        />
      );
      const after = new Map<string, ReactNode>();
      for (const [key, at] of anchored) after.set(key, at.map((a) => preview(a.artifact, a.writes)));
      return { after, foot: tail.map((artifact) => preview(artifact, 1)) };
    },
    [previews, run.run_id],
  );

  const iteration = node.iterations?.find((i) => i.iter === iter);
  const runStatus: RunStatus = isArchived ? "archived" : run.status;
  const showApprove = chatApproveShown(iteration) && approveShown(node, iter, runStatus);
  // The Réponse goes to a node with a live session: the current one by default,
  // or the one chosen in the selector (CORE-464).
  const recipients = useMemo(() => liveSessionNodes(run), [run]);
  const parallel = useMemo(() => parallelNodes(run, nodeId), [run, nodeId]);
  // The rows of the nodes running alongside, slotted in the thread at their time (CORE-482).
  const [feedItems, setFeedItems] = useState<Record<string, ThreadItem[]>>({});
  const onFeedItems = useCallback(
    (id: string, items: ThreadItem[]) => setFeedItems((f) => (f[id] === items ? f : { ...f, [id]: items })),
    [],
  );
  const feeds = useMemo<NodeFeed[]>(
    () => parallel.map((p) => ({ nodeId: p.id, items: feedItems[p.id] ?? [] })),
    [parallel, feedItems],
  );
  const renderFeed = useCallback(
    (id: string, items: ThreadItem[], key: string) => {
      const state = run.nodes[id];
      const name = parallel.find((p) => p.id === id)?.name ?? id;
      return state ? (
        <NodeSection
          key={key}
          runId={run.run_id}
          node={state}
          name={name}
          tone={nodeTone(run, id)}
          items={items}
          onOpen={onSelectNode}
        />
      ) : null;
    },
    [run, parallel, onSelectNode],
  );
  const parallelRows = useMemo(() => ({ feeds, renderFeed }), [feeds, renderFeed]);
  const [chosen, setChosen] = useState<string | null>(null);
  // A phone keeps the line to its field (CORE-484): another node is answered from its own thread,
  // so the Réponse goes to the node read, whatever was chosen on a wider screen.
  const narrow = useNarrowScreen();
  const recipientId = replyRecipient(recipients, nodeId, narrow ? null : chosen);
  const recipient = recipientId ? (run.nodes[recipientId] ?? null) : null;
  // The recipient is named only when there is a choice: two nodes with a live session (CORE-488).
  const choosesRecipient = !narrow && recipients.length >= 2;
  const openTerminal = onOpenTerminal ?? onOpenCanvas;
  // What the agent waits for, said above the box (CORE-488): the thread's last entry tells a
  // permission or a native question apart, when the box answers the node read.
  const [last, setLast] = useState<TranscriptEntry | undefined>(undefined);
  // Another node's Transcript is not read here: its line says no more than its declared wait.
  const needed = recipient ? inputNeeded(recipient, recipientId === nodeId ? last : null) : null;

  // Each Réponse leaving brings the thread back to its bottom, then, when it answers the node read,
  // the person's bubble into view (CORE-484).
  const [sent, setSent] = useState({ count: 0, reveal: false });
  const onSend = useCallback((reveal: boolean) => setSent((s) => ({ count: s.count + 1, reveal })), []);

  // A form of the thread answers through the same Réponse as the box below it.
  const sendForm = useCallback(
    async (text: string): Promise<string | null> => {
      onSend(true);
      try {
        const replied = await replyToNode(run.run_id, nodeId, iter, text);
        return replied ? null : "The reply was not sent";
      } catch (cause) {
        if (cause instanceof ApiError) return apiErrorMessage(cause.body, cause.message);
        return cause instanceof Error ? cause.message : "The reply was not sent";
      }
    },
    [run.run_id, nodeId, iter, onSend],
  );
  // A form belongs to the current node's thread: it answers that node, while it has a live session.
  const canAnswerForm = recipients.some((r) => r.id === nodeId);
  const injectedReply = useMemo<InjectedReply>(
    () => ({ send: canAnswerForm ? sendForm : undefined, answer: null }),
    [canAnswerForm, sendForm],
  );

  // An injected component may fill the Réponse box, never send it (CORE-469).
  const [prefill, setPrefill] = useState<{ id: number; text: string } | null>(null);
  const actions = useMemo<InjectedActions | null>(
    () => (recipient ? { prefillReply: (text) => setPrefill((p) => ({ id: (p?.id ?? 0) + 1, text })) } : null),
    [recipient],
  );

  return (
    <InjectedActionsContext.Provider value={actions}>
      <div className="chat-page__body">
        <InjectedReplyContext.Provider value={injectedReply}>
        <ConversationView
          runId={run.run_id}
          node={node}
          iter={iter}
          live={live}
          onUnreadable={() => {}}
          onOpenTerminal={openTerminal}
          onLast={setLast}
          injected
          parallel={parallelRows}
          sent={sent}
          anchor={anchor}
          renderTail={({ action, since }) =>
            working && (
              <WorkingBar
                name={nodeName}
                action={action}
                since={since ?? node.started_at}
                pending={interrupting}
                refusal={interruptRefusal}
                onInterrupt={() => void interrupt()}
              />
            )
          }
        />
        </InjectedReplyContext.Provider>
        {parallel.map((p) => {
          const state = run.nodes[p.id];
          return state ? <NodeFeedSource key={`${p.id}/${state.iter}`} runId={run.run_id} node={state} onItems={onFeedItems} /> : null;
        })}
      </div>
      {showApprove && (
        <ChatApprove
          node={node}
          selectedIter={iter}
          runStatus={runStatus}
          outputs={gestures.outputsIter === iter ? gestures.outputs : null}
          refused={refused}
          markVerdict={gestures.markVerdict}
          releaseVerdict={gestures.releaseVerdict}
          markComplete={gestures.markComplete}
          release={gestures.releaseCompletion}
        />
      )}
      {recipient && recipientId && (
        <ReplyBox
          // Not keyed by the recipient: the Run's Brouillon stays when the person changes it.
          key={run.run_id}
          runId={run.run_id}
          nodeId={recipientId}
          iter={recipient.iter}
          awaiting={replyAwaited(recipient)}
          proposed={proposedAnswers(recipient)}
          prefill={prefill}
          onSend={() => onSend(recipientId === nodeId)}
          notice={
            needed && (
              <InputNeededLine
                needed={needed}
                name={recipients.find((r) => r.id === recipientId)?.name ?? recipientId}
                onOpenTerminal={openTerminal}
                onShowThread={recipientId === nodeId ? undefined : () => onSelectNode(recipientId)}
              />
            )
          }
          line={{
            name: recipients.find((r) => r.id === recipientId)?.name ?? recipientId,
            leading: choosesRecipient ? (
              <div className="chat-recipient" data-testid="chat-recipient">
                <span>To</span>
                <Select
                  size="sm"
                  label="Send the reply to"
                  value={recipientId}
                  onChange={setChosen}
                  options={recipients.map((r) => ({ value: r.id, label: r.name }))}
                />
              </div>
            ) : undefined,
          }}
        />
      )}
      {expanded && expandedSource && (
        <ExpandedLive expand={expanded}>
          {(header) => (
            <MarkdownArtifactModal
              runId={run.run_id}
              runName={run.name || run.pipeline_name}
              portName={expanded.artifact.name}
              portType={expanded.artifact.port_type}
              source={expandedSource}
              onClose={closeExpanded}
              header={header}
              component={header !== undefined}
            />
          )}
        </ExpandedLive>
      )}
    </InjectedActionsContext.Provider>
  );
}

/**
 * The panel of a live artifact enlarged: one component reads like its frame,
 * as a component of a message does (CORE-482); anything else keeps the file's
 * own header.
 */
function ExpandedLive({ expand, children }: { expand: LiveExpand; children: (header?: ReactNode) => ReactNode }) {
  if (!expand.head) return <>{children()}</>;
  return (
    <ExpandedFrame
      kind={expand.head.kind}
      title={expand.title}
      answer={expand.answer}
      file={expand.file}
      time={expand.time}
    >
      {children}
    </ExpandedFrame>
  );
}
