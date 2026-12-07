import { useCallback, useState, type MouseEvent, type ReactNode } from "react";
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
import type { RunState } from "../../../shared/generated/RunState";
import { chatNodeOf } from "../../model/chatNode";
import { formatCostAmount } from "../../model/costLabel";
import { formatDuration, useRunDuration } from "../../model/runDuration";
import ChatConversation from "./ChatConversation";
import { STATUS_LABELS } from "../nodeDetail/labels";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import ChatPath from "./ChatPath";
import ChatDrawer from "./ChatDrawer";
import "./chatMode.css";

/**
 * The Run's page in Mode Chat (CONTEXT.md « Mode Chat », CORE-461): the Runs
 * on the left (`runsPane`, the lines of the current list), the thread of the
 * current node in the centre with its Réponse box. A presentation of the
 * Sélection `run`, with the address of the Mode Canvas: the node of the
 * Sélection (`selectedNodeId`) is the one read. The Path (CORE-463) is on the
 * right. Retry, Start, Stop, the terminal and the node's settings
 * stay in the Mode Canvas, one click away (« Open the whole pipeline »).
 */
export default function ChatModePage({
  run,
  selectedNodeId,
  runsPane,
  edges = null,
  onOpenCanvas,
  onSelectNode,
}: {
  /** The Run of the Sélection once its state is loaded. */
  run: RunState | null;
  /** The node the Sélection names, if any. */
  selectedNodeId: string | null;
  /** The list of the Runs (the left zone). */
  runsPane: ReactNode;
  /** The Run's pipeline edges (the open Run tab), for the Path; the snapshot's when absent. */
  edges?: EdgeDef[] | null;
  /** « Open the whole pipeline »: the Mode Canvas, same address. */
  onOpenCanvas: () => void;
  /** A node chosen in the thread or the Path becomes the Sélection's node. */
  onSelectNode?: (nodeId: string) => void;
}) {
  const nodeId = run ? chatNodeOf(run, selectedNodeId) : null;
  const node = run && nodeId ? (run.nodes[nodeId] ?? null) : null;
  const notStarted = !!nodeId && (!node || node.status === "pending");
  const duration = formatDuration(
    useRunDuration(run?.started_at, run?.completed_at, run?.status),
  );
  const cost =
    run?.cost && !run.cost.partial && run.cost.usd > 0
      ? formatCostAmount(run.cost.usd, false, true)
      : null;
  const def =
    run && nodeId ? run.node_defs.find((d) => d.id === nodeId) : undefined;
  const live =
    !!node &&
    !notStarted &&
    run?.status !== "archived" &&
    (node.status === "running" || node.status === "awaiting_user");
  const isScript = def?.node_type === "script";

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
    <div className="chat-page" data-testid="chat-page">
      <ChatDrawer
        className="chat-page__runs"
        testId="chat-runs"
        label="Runs"
        open={drawer === "runs"}
        onClose={closeDrawer}
        onClick={onRunsClick}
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
          <div className="chat-page__title">
            <span className="chat-page__node" data-testid="chat-node-name">
              {def?.name || nodeId || run?.name || "Run"}
            </span>
            {run && (
              <span className="chat-page__run" data-testid="chat-run-name">
                {run.name || run.pipeline_name}
                {(duration || cost) &&
                  ` · ${[duration, cost].filter(Boolean).join(" · ")}`}
              </span>
            )}
            {run && nodeId && (
              <span className="chat-page__crumb" data-testid="chat-breadcrumb">
                {run.pipeline_name}
                <ChevronRight size={12} aria-hidden="true" />
                {def?.name || nodeId}
              </span>
            )}
          </div>
          {node && (
            <span className="chat-page__status">
              {STATUS_LABELS[node.status]}
            </span>
          )}
          {run && node && !notStarted && !isScript && (
            <Button
              icon={SquareTerminal}
              onClick={onOpenCanvas}
              data-testid="chat-open-terminal"
            >
              Terminal
            </Button>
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
            label="Open the whole pipeline"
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
          <ChatConversation
            key={`${run.run_id}/${nodeId}/${node.iter}`}
            run={run}
            node={node}
            nodeName={def?.name || nodeId}
            onOpenCanvas={onOpenCanvas}
            onSelectNode={(id) => onSelectNode?.(id)}
          />
        )}
      </section>
      <ChatDrawer
        className="chat-page__path"
        testId="chat-path-zone"
        label="Path"
        open={drawer === "path"}
        onClose={closeDrawer}
      >
        {run && nodeId && (
          <ChatPath
            run={run}
            nodeId={nodeId}
            edges={edges}
            live={live}
            onOpenCanvas={onOpenCanvas}
            onSelectNode={onSelectNode}
          />
        )}
      </ChatDrawer>
    </div>
  );
}
