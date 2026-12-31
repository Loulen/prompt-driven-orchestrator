/** What cancelling a Run stops and what it keeps, as its confirmation says it. */
import type { NodeProgress } from "../../shared/generated/NodeProgress";
import type { RunState } from "../../shared/generated/RunState";
import type { RunStatus } from "../../shared/generated/RunStatus";
import { listed } from "../../shared/lib/listed";

/** Whether a node of this status has a session that runs. */
export function isAtWork(status: NodeProgress["status"] | undefined): boolean {
  return status === "running" || status === "awaiting_user";
}

/** The nodes of `run`, in its pipeline's order, as the list has them. */
export function progressOf(run: Pick<RunState, "nodes" | "node_defs">): NodeProgress[] {
  const names = new Map((run.node_defs ?? []).map((d) => [d.id, d.name || d.id]));
  const order = [...names.keys(), ...Object.keys(run.nodes).filter((id) => !names.has(id))];
  return order
    .filter((id) => run.nodes[id])
    .map((id) => ({ id, name: names.get(id) ?? id, status: run.nodes[id].status }));
}

export function cancelRunText(status: RunStatus, nodes: readonly NodeProgress[]): { stops: string; keeps: string } {
  if (status === "waiting_for_runner" || status === "preparing") {
    return { stops: "No node has started yet.", keeps: "The run ends here: it cannot be reopened, only launched again." };
  }
  const names = nodes.filter((n) => isAtWork(n.status)).map((n) => n.name ?? n.id);
  return {
    stops:
      names.length === 0
        ? "No agent is at work."
        : `Stops ${names.length} ${names.length === 1 ? "agent" : "agents"} at work: ${listed(names)}.`,
    keeps: "The working folder and the finished nodes are kept. Reopen starts again from there.",
  };
}
