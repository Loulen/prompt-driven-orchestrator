import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ApiError, apiErrorMessage } from "../../../shared/http/client";
import { replyToNode } from "../../../session/api/sessions";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { RunState } from "../../../shared/generated/RunState";
import type { RunStatus } from "../../../shared/generated/RunStatus";
import { interruptNode } from "../../../session/api/interrupt";
import { agentWorking, chatApproveShown, producedFiles } from "../../model/chatWork";
import { approveShown } from "../../model/approve";
import { proposedAnswers, replyAwaited } from "../../model/reply";
import { liveSessionNodes, replyRecipient } from "../../model/chatNode";
import { sectionKey, type ThreadSection } from "../../model/threadSections";
import { Select } from "../../../shared/ui/kit";
import { useNarrowScreen } from "../../../hooks/usePanelCollapse";
import { useNodeGestureRefusals } from "../../store/useNodeGestureRefusals";
import { useNodeRun } from "../../store/useNodeRun";
import ChatApprove from "./ChatApprove";
import ChatVerdicts from "./ChatVerdicts";
import type { ThreadTail } from "../nodeDetail/conversation/ConversationView";
import type { LiveArtifactIO } from "../../../shared/generated/LiveArtifactIO";
import ReplyBox from "../nodeDetail/conversation/ReplyBox";
import { SecretNotice } from "../nodeDetail/conversation/SecretRequestCard";
import { InjectedActionsContext, type InjectedActions } from "./injected/InjectedActions";
import MarkdownArtifactModal, { type ArtifactSource } from "../MarkdownArtifactModal";
import type { InjectedReply } from "./injected/replyContext";
import { LiveExpandContext, type LiveExpand } from "./liveExpand";
import ExpandedFrame from "./ExpandedFrame";
import WorkingBar from "./WorkingBar";
import ChatThread, { type ThreadFocus } from "./ChatThread";
import type { SectionExtras } from "./NodeSection";
import InputNeededLine from "./InputNeededLine";
import { inputNeeded } from "../../model/inputNeeded";
import { awaitsSecret } from "../../model/secretRequest";
import type { TranscriptEntry } from "../../../shared/generated/TranscriptEntry";

const NO_LIVE: LiveArtifactIO[] = [];

/**
 * The gestures of the current node (`useNodeRun`, the Rights asked once for
 * the Run), keyed by the node and its iteration: Approve in its two places,
 * why it was turned down, and its live artifacts handed to the thread. Of a node
 * the thread left (`current` false), only why its Approve was turned down, once
 * its session ended. Draws nothing else.
 */
function NodeGestures({
  run,
  node,
  nodeName,
  current,
  onGesture,
  onLive,
}: {
  run: RunState;
  node: NodeState;
  nodeName: string;
  current: boolean;
  /** Approve (or its menu) was just clicked on this node. */
  onGesture: (nodeId: string) => void;
  onLive: (artifacts: LiveArtifactIO[]) => void;
}) {
  const iter = node.iter;
  const isArchived = run.status === "archived";
  const gestures = useNodeRun(run.run_id, node, iter, { isArchived, nodeName, withPrompt: false });
  const refused = useNodeGestureRefusals(run.run_id, node.node_id);
  useEffect(() => {
    if (current) onLive(gestures.live);
  }, [current, gestures.live, onLive]);
  const iteration = node.iterations?.find((i) => i.iter === iter);
  const runStatus: RunStatus = isArchived ? "archived" : run.status;
  const { markVerdict, releaseVerdict } = gestures;
  const sessionLives = node.status === "running" || node.status === "awaiting_user";
  const gesture = (send: () => Promise<void>) => () => {
    onGesture(node.node_id);
    void send();
  };
  return (
    <>
      {(current || !sessionLives) && (
        <ChatVerdicts status={node.status} selectedIter={iter} releaseVerdict={releaseVerdict} markVerdict={markVerdict} />
      )}
      {current && chatApproveShown(iteration) && approveShown(node, iter, runStatus) && (
        <ChatApprove
          node={node}
          selectedIter={iter}
          runStatus={runStatus}
          outputs={gestures.outputsIter === iter ? gestures.outputs : null}
          refused={refused}
          markVerdict={markVerdict}
          releaseVerdict={releaseVerdict}
          markComplete={gesture(gestures.markComplete)}
          release={gesture(gestures.releaseCompletion)}
        />
      )}
    </>
  );
}

/**
 * The thread of the whole Run and what the Mode Chat lets a person do in it
 * (CORE-462, CORE-489): the sections of every node (`ChatThread`); in the
 * current node's live section, the « is working… » line with Interrupt; in
 * every section, the live artifacts carrying a component, each under the row
 * of actions that last wrote it (CORE-483, CORE-490), Expand opening them
 * here; Approve on an interactive node (in the head
 * and the Path, `ChatApprove`); the Réponse box, which always goes to a node
 * with a live session, whatever section is on screen. Retry, Start, Restart
 * and Stop are not here.
 */
export default function ChatConversation({
  run,
  nodeId,
  nodeName,
  selectedNodeId,
  sections,
  showBrief,
  focus,
  liveRequest,
  onScreen,
  onReaderMove,
  onOpenCanvas,
  onOpenTerminal,
  onSelectNode,
  note,
}: {
  run: RunState;
  /** The node the bottom of the thread is about (the live one), started or not: its gestures and Réponse. */
  nodeId: string;
  nodeName: string;
  /** The node the person chose to read, if any. */
  selectedNodeId: string | null;
  sections: readonly ThreadSection[];
  showBrief: boolean;
  focus: ThreadFocus;
  liveRequest: number;
  /** The section on screen changed: its key, `null` at the bottom. */
  onScreen: (key: string | null) => void;
  /** The reader moves in the thread by themselves. */
  onReaderMove?: () => void;
  onOpenCanvas: () => void;
  /** The node's terminal, in the thread's place (CORE-488); the Mode Canvas when absent. */
  onOpenTerminal?: () => void;
  /** Bring another node into view (the input-needed line of a node not at the bottom). */
  onSelectNode?: (nodeId: string) => void;
  /** A line under the last section: why the current node has none. */
  note?: string | null;
}) {
  const node: NodeState | null = run.nodes[nodeId] ?? null;
  const iter = node?.iter ?? 0;
  const nodeKey = sectionKey(nodeId, iter);
  const isArchived = run.status === "archived";
  const live = !!node && !isArchived && (node.status === "running" || node.status === "awaiting_user");
  const working = !!node && agentWorking(node, iter, live);
  const started = !!node && node.status !== "pending" && node.status !== "waiting";

  // The interrupt of the current node: a new node starts with none.
  const [interrupting, setInterrupting] = useState(false);
  const [interruptRefusal, setInterruptRefusal] = useState<string | null>(null);
  const [interruptKey, setInterruptKey] = useState(nodeKey);
  if (interruptKey !== nodeKey) {
    setInterruptKey(nodeKey);
    setInterrupting(false);
    setInterruptRefusal(null);
  }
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

  // CORE-723: the node whose Approve was clicked last. Stopped while another one works, it is no
  // longer the current node: its gestures stay to say why Approve was turned down, unless the
  // person chose to read another node since.
  const [approved, setApproved] = useState<string | null>(null);
  const left = approved !== nodeId && (selectedNodeId === null || selectedNodeId === approved) ? approved : null;
  const gestured = [started ? node : null, left ? run.nodes[left] : null].filter((n) => !!n);

  // The current node's live artifacts, as its gestures read them.
  const [liveArtifacts, setLiveArtifacts] = useState<{ key: string; items: LiveArtifactIO[] }>({ key: nodeKey, items: NO_LIVE });
  const onLive = useCallback((items: LiveArtifactIO[]) => setLiveArtifacts({ key: nodeKey, items }), [nodeKey]);
  const liveItems = liveArtifacts.key === nodeKey ? liveArtifacts.items : NO_LIVE;

  // The live artifact enlarged, and the component it is when alone in its file (CORE-482).
  const [expanded, setExpanded] = useState<LiveExpand | null>(null);
  const expandedSource = useMemo<ArtifactSource | null>(
    () => (expanded ? { kind: "static", files: producedFiles(expanded.artifact) } : null),
    [expanded],
  );
  const closeExpanded = useCallback(() => setExpanded(null), []);

  // The Réponse goes to a node with a live session: the current one by default,
  // or the one chosen in the selector (CORE-464).
  const recipients = useMemo(() => liveSessionNodes(run), [run]);
  const [chosen, setChosen] = useState<string | null>(null);
  // A phone keeps the line to its field (CORE-484): no selector there, so the Réponse goes to the
  // bottom node, whatever was chosen on a wider screen.
  const narrow = useNarrowScreen();
  const recipientId = replyRecipient(recipients, nodeId, narrow ? null : chosen);
  const recipient = recipientId ? (run.nodes[recipientId] ?? null) : null;
  // The recipient is named only when there is a choice: two nodes with a live session (CORE-488).
  const choosesRecipient = !narrow && recipients.length >= 2;
  const openTerminal = onOpenTerminal ?? onOpenCanvas;
  // What the agent waits for, said above the box (CORE-488): the current node's section hands
  // its Transcript's last entry, which tells a permission or a native question apart.
  const [last, setLast] = useState<TranscriptEntry | undefined>(undefined);
  const [lastKey, setLastKey] = useState(nodeKey);
  if (lastKey !== nodeKey) {
    setLastKey(nodeKey);
    setLast(undefined);
  }
  // Another node's Transcript is not read here: its line says no more than its declared wait.
  const needed = recipient ? inputNeeded(recipient, recipientId === nodeId ? last : null) : null;

  // Each Réponse leaving brings the thread back to its bottom, then the person's bubble into view (CORE-484).
  const [sent, setSent] = useState<{ count: number; nodeId: string | null }>({ count: 0, nodeId: null });
  const onSend = useCallback((to: string) => setSent((s) => ({ count: s.count + 1, nodeId: to })), []);

  // A form of the thread answers through the same Réponse as the box below it.
  const sendForm = useCallback(
    async (text: string): Promise<string | null> => {
      onSend(nodeId);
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
  // A form belongs to the current node's live section: it answers that node, while it has a live session.
  const canAnswerForm = recipients.some((r) => r.id === nodeId);
  const injectedReply = useMemo<InjectedReply>(
    () => ({ send: canAnswerForm ? sendForm : undefined, answer: null }),
    [canAnswerForm, sendForm],
  );

  // What the current node's live section carries: its live artifacts, its « is working… » line, its forms.
  const renderTail = useCallback(
    ({ action, since }: ThreadTail) =>
      working && node ? (
        <WorkingBar
          name={nodeName}
          action={action}
          since={since ?? node.started_at}
          pending={interrupting}
          refusal={interruptRefusal}
          last={last}
          onInterrupt={() => void interrupt()}
        />
      ) : null,
    [working, node, nodeName, interrupting, interruptRefusal, interrupt, last],
  );
  const current = useMemo<SectionExtras>(
    () => ({ live: liveItems, renderTail, reply: injectedReply, onLast: setLast }),
    [liveItems, renderTail, injectedReply],
  );
  const extras = useCallback((section: ThreadSection) => (section.key === nodeKey ? current : undefined), [nodeKey, current]);

  // The bottom of the thread, where « Back to … » goes: the last section, named by the last that was not skipped.
  const bottom = sections.findLast((s) => s.status !== "skipped") ?? sections[sections.length - 1];
  const liveName = useMemo(
    () => (bottom ? { name: bottom.name, live: bottom.live } : null),
    [bottom],
  );

  // An injected component may fill the Réponse box, never send it (CORE-469).
  const [prefill, setPrefill] = useState<{ id: number; text: string } | null>(null);
  const actions = useMemo<InjectedActions | null>(
    () => (recipient ? { prefillReply: (text) => setPrefill((p) => ({ id: (p?.id ?? 0) + 1, text })) } : null),
    [recipient],
  );

  return (
    <InjectedActionsContext.Provider value={actions}>
      <LiveExpandContext.Provider value={setExpanded}>
      <ChatThread
        run={run}
        sections={sections}
        showBrief={showBrief}
        focus={focus}
        liveRequest={liveRequest}
        sent={sent}
        liveName={liveName}
        onScreen={onScreen}
        onReaderMove={onReaderMove}
        onOpenTerminal={openTerminal}
        extras={extras}
        note={note}
      />
      </LiveExpandContext.Provider>
      {gestured.map((n) => (
        <NodeGestures
          key={sectionKey(n.node_id, n.iter)}
          run={run}
          node={n}
          nodeName={nodeName}
          current={n === node}
          onGesture={setApproved}
          onLive={onLive}
        />
      ))}
      {recipient && recipientId && (
        <ReplyBox
          // Not keyed by the recipient: the Run's Brouillon stays when the person changes it.
          key={run.run_id}
          runId={run.run_id}
          nodeId={recipientId}
          iter={recipient.iter}
          awaiting={replyAwaited(recipient)}
          awaitsAbove={awaitsSecret(recipient)}
          proposed={proposedAnswers(recipient)}
          prefill={prefill}
          onSend={() => onSend(recipientId)}
          // The terminal this thread opens is its node's: offered when the Réponse went there.
          onOpenTerminal={recipientId === nodeId ? openTerminal : undefined}
          notice={
            needed && (
              <>
                <InputNeededLine
                  needed={needed}
                  name={recipients.find((r) => r.id === recipientId)?.name ?? recipientId}
                  onOpenTerminal={openTerminal}
                  onShowThread={recipientId === nodeId || !onSelectNode ? undefined : () => onSelectNode(recipientId)}
                />
                {needed.kind === "secret" && <SecretNotice />}
              </>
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
