import { useState } from "react";
import { Repeat } from "lucide-react";
import { NodeCard } from "../../../pipeline/components/NodeCard";
import { NodeCardHead } from "../../../pipeline/components/NodeCardParts";
import { NodeTypeIcon } from "../../../pipeline/components/NodeTypeIcon";
import type { RunState } from "../../../shared/generated/RunState";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import type { LoopRegion } from "../../../shared/generated/LoopRegion";
import { CollapseButton } from "../../../shared/ui/PanelRail";
import { deriveEdgeTrigger } from "../../../lib/edgeTrigger";
import { conditionPredicates } from "../../model/conditionLabel";
import { chatPathOf, edgesOfRunState, nodeCounter, type NodeCounter, type PathExit, type PathNode } from "../../model/chatPath";
import { formatCostAmount } from "../../model/costLabel";
import { formatDuration, useRunDuration } from "../../model/runDuration";
import ChatFiles from "./ChatFiles";
import "../../../pipeline/components/canvas.css";

function nodeType(run: RunState, id: string) {
  return run.node_defs.find((d) => d.id === id);
}

function PathCard({
  run,
  node,
  role,
  counter = null,
  onSelect,
}: {
  run: RunState;
  node: PathNode;
  role: "previous" | "current" | "next" | "other";
  /** The current node's counter, the head's (`nodeCounter`). */
  counter?: NodeCounter | null;
  onSelect?: (id: string) => void;
}) {
  const def = nodeType(run, node.id);
  const state = run.nodes[node.id];
  const duration = formatDuration(
    useRunDuration(state?.started_at, state?.completed_at, run.status),
  );
  const cost =
    state?.cost && !state.cost.partial && (state.cost.usd ?? 0) > 0
      ? formatCostAmount(state.cost.usd, false, true)
      : null;
  const card = (
    <NodeCard
      compact={role !== "current"}
      status={node.status}
      selected={role === "current"}
    >
      <NodeCardHead
        type={
          <NodeTypeIcon
            type={def?.node_type ?? "agent"}
            interactive={undefined}
            size={12}
            className="cv-n__type"
          />
        }
        name={node.name}
        flags={
          counter ? (
            <span className="chat-path__iter" title={counter.title} data-testid="chat-path-iter">
              {counter.label}
            </span>
          ) : undefined
        }
        status={node.status}
      />
      {role === "current" && (
        <dl className="chat-path__meta" data-testid="chat-path-meta">
          {state?.agent?.model && <dd data-k="model">{state.agent.model}</dd>}
          {state?.agent?.effort && <dd data-k="effort">{state.agent.effort}</dd>}
          {duration && <dd data-k="duration">{duration}</dd>}
          {cost && <dd data-k="cost">{cost}</dd>}
        </dl>
      )}
    </NodeCard>
  );
  return onSelect && role !== "current" ? (
    <button
      type="button"
      className="chat-path__pick"
      title={`Open ${node.name}`}
      onClick={() => onSelect(node.id)}
      data-testid="chat-path-pick"
      data-node={node.id}
    >
      {card}
    </button>
  ) : (
    card
  );
}

function ExitDetail({ run, exit }: { run: RunState; exit: PathExit }) {
  const predicates = conditionPredicates(exit.edge.when);
  const trigger = deriveEdgeTrigger(run, exit.edge);
  return (
    <div className="chat-path__detail" data-testid="chat-exit-detail">
      {exit.isElse ? (
        <p>Fallback: taken when no other exit of this output matched.</p>
      ) : predicates.length === 0 ? (
        <p>No condition: always taken.</p>
      ) : (
        <ul className="chat-path__preds">
          {predicates.map((p, i) => (
            <li key={i} data-testid="chat-exit-predicate">
              <code>{p.field}</code> {p.op && <span>{p.op}</span>} <code>{p.value}</code>
            </li>
          ))}
        </ul>
      )}
      {trigger?.last_value && (
        <p data-testid="chat-exit-last-value">
          Last evaluated: <code>{trigger.last_value}</code>
        </p>
      )}
      {trigger && (
        <p data-testid="chat-exit-iter">
          Iteration {trigger.iter ?? 0} · {trigger.fired ? "taken" : "not taken"}
        </p>
      )}
    </div>
  );
}

/**
 * The right zone of Mode Chat (CORE-463, CORE-481 « mini-flux »): a centred
 * column, the node before (« Previous »), the current node (model, effort,
 * duration, cost, with Approve as its foot), then « Next · when it
 * completes »: each exit's condition as the canvas's edge pill above its
 * target, a loop going back as a dashed card with its counter, an exit taken
 * marked so. No guess of where the Run goes. Then the other nodes that
 * started, and the Files. Reads the Run's pipeline edges (`edges`, from the
 * open Run tab), and the snapshot's own when the tab is not loaded yet.
 */
export default function ChatPath({
  run,
  nodeId,
  edges,
  loops,
  counter,
  live,
  onSelectNode,
  onCollapse,
  approveSlot,
  titled = true,
}: {
  run: RunState;
  nodeId: string;
  edges: EdgeDef[] | null;
  /** The pipeline's loop regions, which tell the node's own loop apart. */
  loops?: readonly LoopRegion[];
  /** The node's counter, the head's (`nodeCounter`); worked out here when not given. */
  counter?: NodeCounter | null;
  live: boolean;
  /** Read another node: the Sélection moves to it. */
  onSelectNode?: (id: string) => void;
  /** Collapses the Path to its rail (wide screens). */
  onCollapse?: () => void;
  /** The place of Approve, under the current node (`ChatApprove`). */
  approveSlot?: (el: HTMLElement | null) => void;
  /** Its own header (title, collapse); a phone drawer's bar has the title already. */
  titled?: boolean;
}) {
  const [opened, setOpened] = useState<string | null>(null);
  const path = chatPathOf(run, nodeId, edges ?? edgesOfRunState(run), loops);
  const current: PathNode = {
    id: nodeId,
    name: nodeType(run, nodeId)?.name || nodeId,
    status: run.nodes[nodeId]?.status ?? "pending",
  };
  const iter = run.nodes[nodeId]?.iter ?? 0;
  // The other nodes that started (running in parallel, or finished): one click reads them.
  const inPath = new Set([nodeId, ...path.previous.map((p) => p.id), ...path.exits.map((x) => x.target.id)]);
  const others: PathNode[] = run.node_defs
    .filter((d) => !inPath.has(d.id) && run.nodes[d.id] && run.nodes[d.id].status !== "pending")
    .map((d) => ({ id: d.id, name: d.name || d.id, status: run.nodes[d.id].status }));
  const openedExit = path.exits.find((x) => x.key === opened) ?? null;

  return (
    <div className="chat-path" data-testid="chat-path">
      {titled && (
        <header className="chat-path__head">
          <h2 className="chat-path__title">Path</h2>
          {onCollapse && (
            <CollapseButton
              side="right"
              size="sm"
              label="Collapse the Path"
              kbd="]"
              onCollapse={onCollapse}
              testId="chat-path-collapse"
            />
          )}
        </header>
      )}
      <div className="chat-path__scroll">
        <div className="chat-flow" aria-label="Path of the node">
          {path.previous.length > 0 && (
            <section aria-label="Previous" data-testid="chat-path-previous">
              <h3 className="chat-path__title">Previous</h3>
              <div className="chat-flow__row">
                {path.previous.map((p) => (
                  <PathCard key={p.id} run={run} node={p} role="previous" onSelect={onSelectNode} />
                ))}
              </div>
              <div className="chat-flow__edge" aria-hidden="true" />
            </section>
          )}
          <section aria-label="Current node" data-testid="chat-path-current">
            <h3 className="chat-path__title">Current node</h3>
            <div className="chat-flow__row">
              <div className="chat-flow__current">
                <PathCard run={run} node={current} role="current" counter={counter === undefined ? nodeCounter(run, nodeId, path) : counter} />
                <div ref={approveSlot} className="chat-flow__approve" data-testid="chat-path-approve" />
              </div>
            </div>
          </section>
          {path.exits.length > 0 && (
            <section aria-label="Next, when it completes" data-testid="chat-path-exits">
              <div className="chat-flow__edge chat-flow__edge--split" aria-hidden="true" />
              <h3 className="chat-path__title">Next · when it completes</h3>
              <div className="chat-flow__exits" data-count={Math.min(path.exits.length, 3)}>
                {path.exits.map((x) => {
                  const on = opened === x.key;
                  return (
                    <div
                      key={x.key}
                      className="chat-flow__exit"
                      data-testid="chat-exit"
                      data-open={on || undefined}
                      data-else={x.isElse || undefined}
                      data-taken={x.taken || undefined}
                    >
                      <div className="chat-flow__stub" aria-hidden="true" />
                      <button
                        type="button"
                        className="cv-pill chat-flow__cond"
                        data-else={x.isElse || undefined}
                        data-selected={on || undefined}
                        aria-expanded={on}
                        title={x.label}
                        data-testid="chat-exit-condition"
                        onClick={() => setOpened(on ? null : x.key)}
                      >
                        {x.label}
                      </button>
                      <div className="chat-flow__stub chat-flow__stub--arrow" aria-hidden="true" />
                      {x.loop ? (
                        <button
                          type="button"
                          className="chat-flow__loop"
                          title={`Back to ${x.target.name}, lap ${x.loop}`}
                          onClick={onSelectNode ? () => onSelectNode(x.target.id) : undefined}
                          data-testid="chat-exit-loop"
                        >
                          <Repeat size={12} strokeWidth={1.5} aria-hidden />
                          <span className="chat-flow__loopname">{x.target.name}</span>
                          <span className="chat-path__pill">{x.loop}</span>
                        </button>
                      ) : (
                        <PathCard run={run} node={x.target} role="next" onSelect={onSelectNode} />
                      )}
                      {x.taken && !x.loop && (
                        <span className="chat-path__pill chat-flow__taken" data-testid="chat-exit-taken">
                          taken
                        </span>
                      )}
                    </div>
                  );
                })}
              </div>
              {openedExit && <ExitDetail run={run} exit={openedExit} />}
            </section>
          )}
        </div>
        {others.length > 0 && (
          <section aria-label="Other nodes" data-testid="chat-path-others" className="chat-path__others">
            <h3 className="chat-path__title">Other nodes</h3>
            {others.map((p) => (
              <div key={p.id} className="chat-path__cardwrap">
                <PathCard run={run} node={p} role="other" onSelect={onSelectNode} />
              </div>
            ))}
          </section>
        )}
        <ChatFiles runId={run.run_id} nodeId={nodeId} iter={iter} live={live} />
      </div>
    </div>
  );
}
