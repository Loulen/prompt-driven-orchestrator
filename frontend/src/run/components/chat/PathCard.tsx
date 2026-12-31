import { Coins, Cpu, Gauge, Timer } from "lucide-react";
import { MetaCell } from "../../../pipeline/components/NodeMeta";
import { NodeCard } from "../../../pipeline/components/NodeCard";
import { NodeCardHead } from "../../../pipeline/components/NodeCardParts";
import { NodeTypeIcon } from "../../../pipeline/components/NodeTypeIcon";
import type { RunState } from "../../../shared/generated/RunState";
import type { NodeCounter, PathNode } from "../../model/chatPath";
import { formatCostAmount } from "../../model/costLabel";
import { formatDuration, useRunDuration } from "../../model/runDuration";
import "../../../pipeline/components/canvas.css";

/** One node of the Path: the canvas's card, compact but for the current node, which shows its meta grid. */
export default function PathCard({
  run,
  node,
  role,
  iter,
  counter = null,
  onSelect,
}: {
  run: RunState;
  node: PathNode;
  role: "previous" | "current" | "last" | "next" | "other";
  /** The iteration the card is about (the current card's); the node's own when absent. */
  iter?: number;
  /** The current node's counter, the head's (`nodeCounter`). */
  counter?: NodeCounter | null;
  onSelect?: (id: string) => void;
}) {
  const def = run.node_defs.find((d) => d.id === node.id);
  const state = run.nodes[node.id];
  const iteration = state?.iterations?.find((i) => i.iter === (iter ?? state.iter));
  // A past iteration reads its own times; the current one the node's.
  const past = !!state && iter !== undefined && iter !== state.iter;
  const duration = formatDuration(
    useRunDuration(
      past ? iteration?.started_at : state?.started_at,
      past ? iteration?.completed_at : state?.completed_at,
      run.status,
    ),
  );
  const cost =
    state?.cost && !state.cost.partial && (state.cost.usd ?? 0) > 0
      ? formatCostAmount(state.cost.usd, false, true)
      : null;
  const card = (
    <NodeCard compact={role !== "current"} status={node.status}>
      <NodeCardHead
        type={
          <NodeTypeIcon
            type={def?.node_type ?? "agent"}
            interactive={iteration?.interactive === true}
            orchestrator={def?.orchestrator === true}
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
      {role === "current" && node.status !== "skipped" && (
        // The canvas's meta grid: model, effort, duration, cost.
        <div className="cv-n__grid" data-testid="chat-path-meta">
          <MetaCell icon={Cpu} title="Model" value={state?.agent?.model} />
          <MetaCell icon={Gauge} title="Effort" value={state?.agent?.effort} />
          <MetaCell icon={Timer} title="Duration" value={duration} />
          <MetaCell icon={Coins} title="Cost" value={past ? null : cost} />
        </div>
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
