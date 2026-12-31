/**
 * Which iterations of a Run ran, and the last of them: what the Mode Chat shows
 * when no node is at work (CONTEXT.md « Nœud courant »).
 */
import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { lapNeverStarted } from "./iterationDuration";

/** One iteration of a node that ran. */
export interface RanNode {
  id: string;
  iter: number;
}

const NOT_RUN: ReadonlySet<NodeStatus> = new Set(["pending", "waiting", "skipped"]);

/** The iterations of a node, or the node itself when it has none, its current one at its freshest status. */
function lapsOf(node: NodeState) {
  if (!node.iterations?.length) return lapNeverStarted(node, node.iter) ? [] : [node];
  return node.iterations.map((it) =>
    it.iter === node.iter ? { ...it, status: node.status, started_at: it.started_at ?? node.started_at } : it,
  );
}

/** The iteration that started last among those that ran, skips left out; `null` when no node ran. */
export function lastRanOf(run: RunState): RanNode | null {
  let last: RanNode | null = null;
  let lastAt = 0;
  for (const def of run.node_defs) {
    if (def.node_type && def.node_type !== "agent" && def.node_type !== "script") continue;
    const node = run.nodes[def.id];
    if (!node) continue;
    for (const { iter, status, started_at } of lapsOf(node)) {
      const at = Date.parse(started_at ?? "") || 0;
      if (NOT_RUN.has(status) || at < lastAt) continue;
      last = { id: def.id, iter };
      lastAt = at;
    }
  }
  return last;
}

/**
 * Whether an iteration was skipped without ever running: the daemon settles it
 * at the instant it skips it. One stopped, then skipped by a person, did run.
 */
export function skippedUnrun(lap: { status: NodeStatus; startedAt: string | null; completedAt: string | null }): boolean {
  return lap.status === "skipped" && (!lap.startedAt || lap.startedAt === lap.completedAt);
}
