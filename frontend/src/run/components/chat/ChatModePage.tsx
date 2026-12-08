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
import TmuxTerminal from "../../../session/components/TmuxTerminal";
import { useChatTerminal } from "./useChatTerminal";
import type { RunState } from "../../../shared/generated/RunState";
import { chatNodeOf } from "../../model/chatNode";
import { chatPathOf, edgesOfRunState, nodeCounter } from "../../model/chatPath";
import ChatConversation from "./ChatConversation";
import { STATUS_LABELS } from "../nodeDetail/labels";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../../shared/generated/LoopRegion";
import { useNarrowScreen, usePanelCollapse, usePanelHotkeys } from "../../../hooks/usePanelCollapse";
import { PanelRail } from "../../../shared/ui/PanelRail";
import ChatPath from "./ChatPath";
import ChatDrawer from "./ChatDrawer";
import { ApproveSlotsContext } from "./approveSlots";
import "./chatMode.css";

/**
 * The Run's page in Mode Chat (CONTEXT.md « Mode Chat », CORE-461): the Runs
 * on the left (`runsPane`, the lines of the current list), the thread of the
 * current node in the centre with its Réponse box. A presentation of the
 * Sélection `run`, with the address of the Mode Canvas: the node of the
 * Sélection (`selectedNodeId`) is the one read. The Path (CORE-463) is on the
 * right. Retry, Start, Stop and the node's settings stay in the Mode Canvas,
 * one click away (« Canvas view »). The head's Terminal shows the node's
 * terminal in the thread's place, the Brouillon going into the agent's input
 * and back (CORE-488, `useChatTerminal`); the Runs and the Path stay.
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
    () => (run && nodeId ? nodeCounter(run, nodeId, chatPathOf(run, nodeId, edges ?? edgesOfRunState(run), loops)) : null),
    [run, nodeId, edges, loops],
  );

  // CORE-481: the Runs and the Path collapse to a rail on a wide screen.
  const runsPanel = usePanelCollapse("runs");
  const pathPanel = usePanelCollapse("path");
  const narrow = useNarrowScreen();
  usePanelHotkeys(runsPanel.toggle, pathPanel.toggle, hotkeys && !narrow);
  // The two places of Approve, filled by the thread (`ChatApprove`).
  const [headSlot, setHeadSlot] = useState<HTMLElement | null>(null);
  const [pathSlot, setPathSlot] = useState<HTMLElement | null>(null);
  const slots = useMemo(() => ({ head: headSlot, path: pathSlot }), [headSlot, pathSlot]);

  // On a phone the Runs and the Path are full-screen drawers (CORE-465); on a
  // wide screen the same zones are side columns and these states do nothing.
  const [drawer, setDrawer] = useState<"runs" | "path" | null>(null);
  const closeDrawer = useCallback(() => setDrawer(null), []);
  const runId = run?.run_id;
  const [drawerRun, setDrawerRun] = useState(runId);
  if (drawerRun !== runId) {
    setDrawerRun(runId);
    setDrawer(null);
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
        {!run || !node || !nodeId || notStarted || isScript ? (
          <div className="chat-page__body">
            <EmptyState icon={MessageSquare} layout="row">
              {!run
                ? "Loading the Run…"
                : !node || !nodeId
                  ? "This Run has no node"
                  : notStarted
                    ? "Not started yet, no conversation to show"
                    : "A script node has no conversation"}
            </EmptyState>
          </div>
        ) : (
          <>
            {terminal.open && (
              <div className="chat-page__terminal" data-mode="dark" data-testid="chat-terminal">
                <TmuxTerminal
                  key={`${run.run_id}/${nodeId}/${node.iter}`}
                  session={`pdo-${run.run_id}-${nodeId}-iter-${node.iter}`}
                  status={node.status}
                  paneSource={{ runId: run.run_id, nodeId, iter: node.iter }}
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
                key={`${run.run_id}/${nodeId}/${node.iter}`}
                run={run}
                node={node}
                nodeName={nodeName || nodeId}
                onOpenCanvas={onOpenCanvas}
                onOpenTerminal={terminal.openTerminal}
                onSelectNode={(id) => onSelectNode?.(id)}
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
        {run && nodeId && (
          <ChatPath
            run={run}
            nodeId={nodeId}
            edges={edges}
            loops={loops}
            counter={counter}
            live={live}
            onSelectNode={onSelectNode}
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
