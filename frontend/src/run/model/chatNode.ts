import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { lastRanOf } from "./lastRan";

/** A node whose session lives: running, or waiting for someone. */
const isActive = (status: NodeStatus | undefined) =>
  status === "running" || status === "awaiting_user";

/** The node's current iteration is interactive (a person can talk to it). */
function isInteractive(run: RunState, id: string): boolean {
  const node = run.nodes[id];
  return node?.iterations?.find((i) => i.iter === node.iter)?.interactive === true;
}

const startedAt = (run: RunState, id: string) =>
  Date.parse(run.nodes[id]?.started_at ?? "") || 0;

/** The most recently started of `ids` (a tie keeps the first in pipeline order). */
function mostRecent(run: RunState, ids: string[]): string | null {
  let best: string | null = null;
  for (const id of ids)
    if (best === null || startedAt(run, id) > startedAt(run, best)) best = id;
  return best;
}

/**
 * The node at work, or that waits for the person (CONTEXT.md « Nœud courant »):
 * among the interactive ones, the most recent running, then the most recent
 * awaiting_user; else the first awaiting_user, then the first running. `null`
 * when none is, or on an archived Run.
 */
export function currentNodeOf(run: RunState): string | null {
  if (run.status === "archived") return null;
  const ids = run.node_defs.map((d) => d.id);
  const interactive = ids.filter((id) => isInteractive(run, id));
  for (const status of ["running", "awaiting_user"] as const) {
    const pick = mostRecent(
      run,
      interactive.filter((id) => run.nodes[id]?.status === status),
    );
    if (pick) return pick;
  }
  for (const status of ["awaiting_user", "running"] as const) {
    const pick = ids.find((id) => run.nodes[id]?.status === status);
    if (pick) return pick;
  }
  return null;
}

/**
 * The node whose conversation the Mode Chat shows (CONTEXT.md « Mode Chat »):
 * the node of the Sélection (the address names it, or a click chose it, started
 * or not) always wins. Else the current node; else the last node that ran, a
 * skipped one only when no other ran; else the first. `null` for a Run without
 * a node.
 */
export function chatNodeOf(
  run: RunState,
  selectedId: string | null,
): string | null {
  if (
    selectedId &&
    (selectedId in run.nodes || run.node_defs.some((d) => d.id === selectedId))
  )
    return selectedId;
  const found = currentNodeOf(run) ?? lastRanOf(run)?.id;
  if (found) return found;
  const ids = run.node_defs.map((d) => d.id);
  const reached = ids.filter(
    (id) => run.nodes[id] && run.nodes[id].status !== "pending",
  );
  return reached[reached.length - 1] ?? ids[0] ?? null;
}

/** A node of the Run whose session lives, and so can read a Réponse. */
export interface ActiveNode {
  id: string;
  name: string;
}

/**
 * The nodes of the Run with a live session a person can answer: running or
 * awaiting_user, an agent (a script has no session), the Run not archived, in
 * pipeline order.
 */
export function liveSessionNodes(run: RunState): ActiveNode[] {
  if (run.status === "archived") return [];
  return run.node_defs
    .filter(
      (d) => d.node_type !== "script" && isActive(run.nodes[d.id]?.status),
    )
    .map((d) => ({ id: d.id, name: d.name || d.id }));
}

/**
 * Who receives the Réponse: the node the person chose in the selector while it
 * still has a live session; else the current node; else the first node with a
 * live session; `null` when none has one.
 */
export function replyRecipient(
  recipients: ActiveNode[],
  currentId: string,
  chosenId: string | null,
): string | null {
  for (const id of [chosenId, currentId])
    if (id && recipients.some((r) => r.id === id)) return id;
  return recipients[0]?.id ?? null;
}
