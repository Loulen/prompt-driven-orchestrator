import { useState } from "react";
import { Workflow } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";
import { NodeCard } from "../../../pipeline/components/NodeCard";
import { NodeCardHead } from "../../../pipeline/components/NodeCardParts";
import { NodeTypeIcon } from "../../../pipeline/components/NodeTypeIcon";
import type { RunState } from "../../../shared/generated/RunState";
import type { EdgeDef } from "../../../shared/generated/EdgeDef";
import { deriveEdgeTrigger } from "../../../lib/edgeTrigger";
import { conditionPredicates } from "../../model/conditionLabel";
import { chatPathOf, edgesOfRunState, type PathExit, type PathNode } from "../../model/chatPath";
import { formatCostAmount } from "../../model/costLabel";
import { formatDuration, useRunDuration } from "../../model/runDuration";
import ChatFiles from "./ChatFiles";

function nodeType(run: RunState, id: string) {
  return run.node_defs.find((d) => d.id === id);
}

function PathCard({
  run,
  node,
  role,
  onSelect,
}: {
  run: RunState;
  node: PathNode;
  role: "previous" | "current" | "other";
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
  const iterations = state?.iterations?.length ?? 0;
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
        flags={role === "current" && iterations > 1 ? <span className="chat-path__iter">{state?.iter ?? 0}/{iterations}</span> : undefined}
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
 * The right zone of Mode Chat (CORE-463, design P1 + N5 + Fi2): the node
 * before, the current node, its exits with the condition of each (Condition |
 * Goes to | likely or loop counter; the detail under a click), then the Files.
 * Reads the Run's pipeline edges (`edges`, from the open Run tab), and the
 * snapshot's own when the tab is not loaded yet.
 */
export default function ChatPath({
  run,
  nodeId,
  edges,
  live,
  onOpenCanvas,
  onSelectNode,
}: {
  run: RunState;
  nodeId: string;
  edges: EdgeDef[] | null;
  live: boolean;
  onOpenCanvas: () => void;
  /** Read another node: the Sélection moves to it. */
  onSelectNode?: (id: string) => void;
}) {
  const [opened, setOpened] = useState<string | null>(null);
  const path = chatPathOf(run, nodeId, edges ?? edgesOfRunState(run));
  const current: PathNode = {
    id: nodeId,
    name: nodeType(run, nodeId)?.name || nodeId,
    status: run.nodes[nodeId]?.status ?? "pending",
  };
  const iter = run.nodes[nodeId]?.iter ?? 0;
  // The other nodes that started (running in parallel, or finished): one click reads them.
  const inPath = new Set([nodeId, ...path.previous.map((p) => p.id)]);
  const others: PathNode[] = run.node_defs
    .filter((d) => !inPath.has(d.id) && run.nodes[d.id] && run.nodes[d.id].status !== "pending")
    .map((d) => ({ id: d.id, name: d.name || d.id, status: run.nodes[d.id].status }));

  return (
    <div className="chat-path" data-testid="chat-path">
      <header className="chat-path__head">
        <h2 className="chat-path__title">Path</h2>
        <IconButton
          icon={Workflow}
          size="sm"
          label="Open the whole pipeline"
          onClick={onOpenCanvas}
          data-testid="chat-path-open-canvas"
        />
      </header>
      <div className="chat-path__scroll">
        {path.previous.length > 0 && (
          <section aria-label="Previous" data-testid="chat-path-previous">
            <h3 className="chat-path__title">Previous</h3>
            {path.previous.map((p) => (
              <div key={p.id} className="chat-path__cardwrap">
                <PathCard run={run} node={p} role="previous" onSelect={onSelectNode} />
              </div>
            ))}
          </section>
        )}
        <section aria-label="Current node" data-testid="chat-path-current">
          <h3 className="chat-path__title">Current node</h3>
          <div className="chat-path__cardwrap">
            <PathCard run={run} node={current} role="current" />
          </div>
        </section>
        {others.length > 0 && (
          <section aria-label="Other nodes" data-testid="chat-path-others">
            <h3 className="chat-path__title">Other nodes</h3>
            {others.map((p) => (
              <div key={p.id} className="chat-path__cardwrap">
                <PathCard run={run} node={p} role="other" onSelect={onSelectNode} />
              </div>
            ))}
          </section>
        )}
        {path.exits.length > 0 && (
          <section aria-label="Node exits" data-testid="chat-path-exits">
            <h3 className="chat-path__title">Node exits</h3>
            <table className="chat-path__table">
              <thead>
                <tr>
                  <th scope="col">Condition</th>
                  <th scope="col">Goes to</th>
                  <th scope="col" aria-label="State" />
                </tr>
              </thead>
              <tbody>
                {path.exits.map((x) => {
                  const on = opened === x.key;
                  return [
                    <tr key={x.key} data-testid="chat-exit" data-open={on || undefined} data-else={x.isElse || undefined}>
                      <td>
                        <button
                          type="button"
                          className="chat-path__cond"
                          aria-expanded={on}
                          title={x.label}
                          data-testid="chat-exit-condition"
                          onClick={() => setOpened(on ? null : x.key)}
                        >
                          {x.label}
                        </button>
                      </td>
                      <td className="chat-path__to" title={x.target.name}>
                        {x.target.name}
                      </td>
                      <td className="chat-path__state">
                        {x.loop ? (
                          <span className="chat-path__pill" data-testid="chat-exit-loop">{x.loop}</span>
                        ) : x.taken ? (
                          <span className="chat-path__pill" data-testid="chat-exit-taken">taken</span>
                        ) : x.likely ? (
                          <span className="chat-path__pill" data-testid="chat-exit-likely">likely</span>
                        ) : null}
                      </td>
                    </tr>,
                    on && (
                      <tr key={`${x.key}#detail`}>
                        <td colSpan={3}>
                          <ExitDetail run={run} exit={x} />
                        </td>
                      </tr>
                    ),
                  ];
                })}
              </tbody>
            </table>
          </section>
        )}
        <ChatFiles runId={run.run_id} nodeId={nodeId} iter={iter} live={live} />
      </div>
    </div>
  );
}
