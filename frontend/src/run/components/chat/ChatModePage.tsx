import { useCallback, useMemo, useState, type MouseEvent, type ReactNode } from "react";
import {
  ChevronRight,
  Menu,
  MessageSquare,
  Route,
  SquareTerminal,
  Workflow,
} from "lucide-react";
import {
  Button,
  EmptyState,
  IconButton,
  StatusIcon,
} from "../../../shared/ui/kit";
import { useChatTerminal } from "./useChatTerminal";
import type { RunState } from "../../../shared/generated/RunState";
import { chatNodeOf } from "../../model/chatNode";
import { chatPathOf, edgesOfRunState, nodeCounter, type PipelineVariables } from "../../model/chatPath";
import { lastRanOf } from "../../model/lastRan";
import { skippedText } from "../../model/skipReason";
import { sectionKey, threadSections } from "../../model/threadSections";
import { useRunBranches } from "../../store/useRunBranches";
import type { LoopDecision } from "../../../pipeline/model/loopDecision";
import { useChatBrief } from "../../../hooks/useChatBrief";
import ChatConversation from "./ChatConversation";
import type { ThreadFocus } from "./ChatThread";
import { STATUS_LABELS } from "../nodeDetail/labels";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../../shared/generated/LoopRegion";
import { useNarrowScreen, usePanelCollapse, usePanelHotkeys } from "../../../hooks/usePanelCollapse";
import { PanelRail } from "../../../shared/ui/PanelRail";
import ChatPath from "./ChatPath";
import ChatDrawer from "./ChatDrawer";
import { ApproveSlotsContext } from "./approveSlots";
import { useApproveSlots } from "./useApproveSlots";
import "./chatMode.css";
import { AGENT_MIN_ROWS } from "../../../session/model/minRows";
import { lazyView } from "../../../shared/lib/lazyView";

const TmuxTerminal = lazyView(() => import("../../../session/components/TmuxTerminal"));

/**
 * The Run's page in Mode Chat (CONTEXT.md « Mode Chat », CORE-461): the Runs
 * on the left (`runsPane`, the lines of the current list), the thread of the
 * whole Run in the centre with its Réponse box (CORE-489). A presentation of
 * the Sélection `run`, with the address of the Mode Canvas: the node of the
 * Sélection (`selectedNodeId`) is the current node, and the thread brings its
 * last section into view. The Path (CORE-463) is on the right; it follows the
 * section on screen, the Sélection does not change. Retry, Start, Stop and the
 * node's settings stay in the Mode Canvas, one click away (« Canvas view »).
 * The head's Terminal shows the node's terminal in the thread's place, the
 * Brouillon going into the agent's input and back (CORE-488,
 * `useChatTerminal`); the Runs and the Path stay.
 *
 * The head of the thread is one line (CORE-481): the node's status, the
 * breadcrumb (pipeline › node), then icons: Approve, Terminal, the switch to
 * the Mode Canvas. The Run's name, its duration and cost are in the Runs list
 * and the Path. On a wide screen the Runs and the Path collapse to a rail
 * (their header's button, `[` and `]`), kept on the device; on a phone they
 * are drawers instead.
 */
export default function ChatModePage({
  run,
  selectedNodeId,
  runsPane,
  runsRail,
  hotkeys = true,
  edges = null,
  loops,
  variables,
  loop = null,
  onOpenCanvas,
  onSelectNode,
}: {
  /** The Run of the Sélection once its state is loaded. */
  run: RunState | null;
  /** The node the Sélection names, if any. */
  selectedNodeId: string | null;
  /** The list of the Runs (the left zone). */
  runsPane: ReactNode;
  /** The Runs list collapsed: its rail (the Runs that need an eye). */
  runsRail?: ReactNode;
  /** `[` and `]` collapse the columns; off while a surface covers the page. */
  hotkeys?: boolean;
  /** The Run's pipeline edges (the open Run tab), for the Path; the snapshot's when absent. */
  edges?: EdgeDef[] | null;
  /** The pipeline's loop regions (the open Run tab), which tell the node's own loop apart. */
  loops?: readonly LoopRegion[];
  /** The pipeline's variables (the open Run tab), whose defaults the conditions and loop bounds read. */
  variables?: PipelineVariables;
  /** The loop the Run waits a decision on: its buttons are in the Path. */
  loop?: LoopDecision | null;
  /** « Canvas view »: the Mode Canvas, same address. */
  onOpenCanvas: () => void;
  /** A node chosen in the thread or the Path becomes the Sélection's node. */
  onSelectNode?: (nodeId: string) => void;
}) {
  const nodeId = run ? chatNodeOf(run, selectedNodeId) : null;
  const node = run && nodeId ? (run.nodes[nodeId] ?? null) : null;
  const notStarted = !!nodeId && (!node || node.status === "pending");
  const def =
    run && nodeId ? run.node_defs.find((d) => d.id === nodeId) : undefined;
  const nodeName = def?.name || nodeId;
  const live =
    !!node &&
    !notStarted &&
    run?.status !== "archived" &&
    (node.status === "running" || node.status === "awaiting_user");
  const isScript = def?.node_type === "script";
  const hasTerminal = !!run && !!node && !notStarted && !isScript;
  const terminal = useChatTerminal(
    hasTerminal && run && node && nodeId
      ? { runId: run.run_id, nodeId, iter: node.iter, live: run.status !== "archived" && (node.status === "running" || node.status === "awaiting_user") }
      : null,
  );
  // One counter for the head, the current card and the loop card of the Path.
  const counter = useMemo(
    () => (run && nodeId ? nodeCounter(run, nodeId, chatPathOf(run, nodeId, edges ?? edgesOfRunState(run), loops, variables), { loops, variables }) : null),
    [run, nodeId, edges, loops, variables],
  );

  // CORE-489: the thread of the whole Run, one section per (node, iteration).
  // A skipped one says why, by the branches the Run took (the Path follows them).
  const { branches } = useRunBranches(run?.run_id);
  const whySkipped = useCallback(
    (id: string, iter: number) => (run ? skippedText(run, id, iter, { edges: edges ?? edgesOfRunState(run), branches, loops }) : ""),
    [run, edges, branches, loops],
  );
  const sections = useMemo(
    () => (run ? threadSections(run) : []).map((s) => (s.status === "skipped" ? { ...s, skipped: whySkipped(s.nodeId, s.iter) } : s)),
    [run, whySkipped],
  );
  const nodeSkipped = node?.status === "skipped" ? whySkipped(node.node_id, node.iter) : null;
  const { shown: showBrief } = useChatBrief();
  // The node whose last section the thread brings into view: the address's, then a Path card's.
  const [focus, setFocus] = useState<ThreadFocus>({ nodeId: selectedNodeId, n: 0 });
  const [focusFrom, setFocusFrom] = useState(selectedNodeId);
  if (focusFrom !== selectedNodeId) {
    setFocusFrom(selectedNodeId);
    setFocus((f) => ({ nodeId: selectedNodeId, n: f.n + 1 }));
  }
  const pickNode = useCallback(
    (id: string) => {
      // The address drives the focus; the node it already names is asked again here.
      if (id === selectedNodeId) setFocus((f) => ({ nodeId: id, n: f.n + 1 }));
      onSelectNode?.(id);
    },
    [onSelectNode, selectedNodeId],
  );
  // The node the bottom of the thread is about, whose gestures the thread carries: the current node
  // while its session lives, else the one the Mode Chat picks with no Sélection (the live node).
  const bottomId = run && nodeId && !live ? (chatNodeOf(run, null) ?? nodeId) : nodeId;
  const bottomNode = run && bottomId ? run.nodes[bottomId] : undefined;
  const bottomLive =
    !!bottomNode && run?.status !== "archived" && (bottomNode.status === "running" || bottomNode.status === "awaiting_user");
  // With none at work, the Path is about the last node that ran, at the lap it ran; about none when none did.
  const lastRan = useMemo(() => (run && !bottomLive ? lastRanOf(run) : null), [run, bottomLive]);
  const bottomKey = lastRan ? sectionKey(lastRan.id, lastRan.iter) : bottomNode && bottomId ? sectionKey(bottomId, bottomNode.iter) : null;
  const bottomName = (run && bottomId && run.node_defs.find((d) => d.id === bottomId)?.name) || bottomId;
  // The section on screen (`null`: the bottom): the Path follows it; the bottom node's own section reads as the bottom.
  const [shownKey, setShownKey] = useState<string | null>(null);
  // A skipped node opened by hand has a line in the thread, or none: the Path stays on it until the
  // reader moves in the thread, goes back to the end or opens another node.
  const [left, setLeft] = useState<number | null>(null);
  const leave = useCallback(() => setLeft(focus.n), [focus.n]);
  const opened =
    node && nodeSkipped !== null && nodeId === selectedNodeId && left !== focus.n
      ? { key: sectionKey(node.node_id, node.iter), nodeId: node.node_id, iter: node.iter, live: false }
      : undefined;
  const shown = opened ?? (shownKey && shownKey !== bottomKey ? sections.find((s) => s.key === shownKey) : undefined);
  const pathNodeId = shown?.nodeId ?? (bottomLive ? bottomId : (lastRan?.id ?? null));
  const pathKey = shown?.key ?? null;
  // The Path's mini flow slides down when the reader goes up the thread, up when they go down.
  const order = (key: string | null) => (key === null ? sections.length : sections.findIndex((s) => s.key === key));
  const [slide, setSlide] = useState<{ key: string | null; dir: "up" | "down" | null }>({ key: null, dir: null });
  if (slide.key !== pathKey) setSlide({ key: pathKey, dir: order(pathKey) < order(slide.key) ? "down" : "up" });
  const [liveRequest, setLiveRequest] = useState(0);
  const toLive = useCallback(() => {
    leave();
    setLiveRequest((n) => n + 1);
  }, [leave]);

  // CORE-481: the Runs and the Path collapse to a rail on a wide screen.
  const runsPanel = usePanelCollapse("runs");
  const pathPanel = usePanelCollapse("path");
  const narrow = useNarrowScreen();
  usePanelHotkeys(runsPanel.toggle, pathPanel.toggle, hotkeys && !narrow);

  // On a phone the Runs and the Path are full-screen drawers (CORE-465); on a
  // wide screen the same zones are side columns and these states do nothing.
  const [drawer, setDrawer] = useState<"runs" | "path" | null>(null);
  const closeDrawer = useCallback(() => setDrawer(null), []);
  // The places of Approve and of its refusal, filled by the thread (`ChatApprove`, `ChatVerdicts`).
  const { slots, setHeadSlot, setPathSlot, setHeadVerdict, setPathVerdict } = useApproveSlots({
    headApprove: bottomId === nodeId,
    pathCovers: narrow && drawer === "path",
  });
  const runId = run?.run_id;
  const [drawerRun, setDrawerRun] = useState(runId);
  if (drawerRun !== runId) {
    setDrawerRun(runId);
    setDrawer(null);
    setShownKey(null);
    setSlide({ key: null, dir: null });
  }
  /** Choosing a Run in the list closes it: the thread is what was asked for. */
  const onRunsClick = (e: MouseEvent<HTMLElement>) => {
    if ((e.target as HTMLElement).closest(".lp-row")) closeDrawer();
  };

  return (
    <ApproveSlotsContext.Provider value={slots}>
    <div className="chat-page" data-testid="chat-page">
      <ChatDrawer
        className="chat-page__runs"
        testId="chat-runs"
        label="Runs"
        open={drawer === "runs"}
        onClose={closeDrawer}
        onClick={onRunsClick}
        collapsed={runsPanel.collapsed}
        rail={runsRail}
      >
        {runsPane}
      </ChatDrawer>
      <section
        className="chat-page__thread"
        aria-label="Conversation"
        data-testid="chat-thread"
      >
        <header className="chat-page__head">
          <IconButton
            icon={Menu}
            label="Runs"
            onClick={() => setDrawer("runs")}
            className="chat-page__only-phone"
            data-testid="chat-open-runs"
          />
          {node && (
            <StatusIcon
              kind="node"
              status={node.status}
              title={STATUS_LABELS[node.status]}
            />
          )}
          <nav className="chat-page__crumb" aria-label="Breadcrumb" data-testid="chat-breadcrumb">
            {run && (
              <span className="chat-page__crumb-pipe" title={`Pipeline: ${run.pipeline_name}`}>
                {run.pipeline_name}
              </span>
            )}
            {run && nodeId && (
              <>
                <ChevronRight size={12} aria-hidden="true" className="chat-page__crumb-chev" />
                <span className="chat-page__crumb-node" title={`Node: ${nodeName}`} data-testid="chat-node-name">
                  {nodeName}
                </span>
                {node && counter && (
                  <span className="chat-page__crumb-iter" title={counter.title} data-testid="chat-node-iter">
                    {counter.label}
                  </span>
                )}
              </>
            )}
          </nav>
          <span ref={setHeadSlot} className="chat-page__approve-slot" />
          {hasTerminal && (
            <IconButton
              icon={SquareTerminal}
              label="Terminal"
              description={
                terminal.open ? "Back to the conversation" : "The agent's terminal, in the conversation's place"
              }
              pressed={terminal.open}
              onClick={terminal.toggle}
              data-testid="chat-open-terminal"
            />
          )}
          <IconButton
            icon={Route}
            label="Path"
            onClick={() => setDrawer("path")}
            className="chat-page__only-phone"
            data-testid="chat-open-path"
          />
          <IconButton
            icon={Workflow}
            label="Canvas view"
            description="The whole pipeline"
            onClick={onOpenCanvas}
            data-testid="chat-open-canvas"
          />
        </header>
        <div ref={setHeadVerdict} className="chat-page__verdicts" />
        {!run || !nodeId || sections.length === 0 ? (
          <div className="chat-page__body">
            <EmptyState icon={MessageSquare} layout="row">
              {!run
                ? "Loading the Run…"
                : !nodeId
                  ? "This Run has no node"
                  : (nodeSkipped ??
                    (isScript ? "A script node has no conversation" : "Not started yet, no conversation to show"))}
            </EmptyState>
          </div>
        ) : (
          <>
            {terminal.open && node && (
              <div className="chat-page__terminal" data-mode="dark" data-testid="chat-terminal">
                <TmuxTerminal
                  key={`${run.run_id}/${nodeId}/${node.iter}`}
                  session={`pdo-${run.run_id}-${nodeId}-iter-${node.iter}`}
                  status={node.status}
                  paneSource={{ runId: run.run_id, nodeId, iter: node.iter }}
                  minRows={AGENT_MIN_ROWS}
                  toolbarEnd={
                    <Button size="sm" tone="ghost" onClick={terminal.closeTerminal} data-testid="chat-terminal-back">
                      Back to the conversation
                    </Button>
                  }
                />
              </div>
            )}
            {/* Kept mounted under the terminal: Approve stays in the head and the Path, and the
                thread comes back where it was read. */}
            <div className="chat-page__conv" hidden={terminal.open} data-testid="chat-conversation">
              <ChatConversation
                key={run.run_id}
                run={run}
                nodeId={bottomId ?? nodeId}
                nodeName={bottomName || nodeId}
                selectedNodeId={selectedNodeId}
                sections={sections}
                showBrief={showBrief}
                focus={focus}
                liveRequest={liveRequest}
                onScreen={setShownKey}
                onReaderMove={leave}
                onOpenCanvas={onOpenCanvas}
                onOpenTerminal={terminal.openTerminal}
                onSelectNode={pickNode}
                note={
                  notStarted
                    ? `${nodeName} has not started yet`
                    : isScript
                      ? `${nodeName}${nodeSkipped ? `: ${nodeSkipped}` : " is a script node: no conversation"}`
                      : null
                }
              />
            </div>
          </>
        )}
      </section>
      <ChatDrawer
        className="chat-page__path"
        testId="chat-path-zone"
        label="Path"
        open={drawer === "path"}
        onClose={closeDrawer}
        collapsed={pathPanel.collapsed}
        rail={
          <PanelRail
            side="right"
            label="Path"
            expandLabel="Expand the Path"
            kbd="]"
            onExpand={() => pathPanel.setCollapsed(false)}
            testId="path-rail"
          />
        }
      >
        <div ref={setPathVerdict} className="chat-page__verdicts" />
        {run && (
          <ChatPath
            run={run}
            nodeId={pathNodeId}
            iter={shown?.iter ?? lastRan?.iter}
            edges={edges}
            loops={loops}
            variables={variables}
            counter={shown || bottomId !== nodeId ? undefined : counter}
            live={shown ? shown.live : bottomLive}
            settled={!bottomLive}
            loop={loop}
            skipped={shown ? whySkipped(shown.nodeId, shown.iter) : undefined}
            onScreen={!!shown}
            onLive={toLive}
            slide={slide}
            onSelectNode={pickNode}
            onCollapse={() => pathPanel.setCollapsed(true)}
            approveSlot={setPathSlot}
            titled={!narrow}
          />
        )}
      </ChatDrawer>
    </div>
    </ApproveSlotsContext.Provider>
  );
}
