import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { RunState } from "../../shared/generated/RunState";
import { landingNode } from "./orchestration";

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
 * The node whose conversation the Mode Chat shows (CONTEXT.md « Mode Chat »,
 * « Nœud courant »): the node of the Sélection (the address names it, or a
 * click chose it, started or not) always wins. Else, among the interactive
 * nodes, the most recent running one, then the most recent awaiting_user one;
 * else the node that needs a look (the landing node); else the last node that
 * started; else the first. `null` for a Run without a node.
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
  const ids = run.node_defs.map((d) => d.id);
  const interactive = ids.filter((id) => isInteractive(run, id));
  for (const status of ["running", "awaiting_user"] as const) {
    const pick = mostRecent(
      run,
      interactive.filter((id) => run.nodes[id]?.status === status),
    );
    if (pick) return pick;
  }
  const landing = landingNode(run);
  if (landing) return landing;
  const started = ids.filter(
    (id) => run.nodes[id] && run.nodes[id].status !== "pending",
  );
  return started[started.length - 1] ?? ids[0] ?? null;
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
 * The nodes that run alongside the current one without being talked to: live,
 * not interactive, not the current node. Their messages are interleaved in the
 * thread under a separator with their name.
 */
export function parallelNodes(run: RunState, currentId: string): ActiveNode[] {
  return liveSessionNodes(run).filter(
    (n) => n.id !== currentId && !isInteractive(run, n.id),
  );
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

/** How many colours tell the parallel nodes apart (status tokens, cycled). */
export const NODE_TONES = 4;

/** The colour of a node's bubbles: its place in the pipeline, stable while it runs. */
export function nodeTone(run: RunState, id: string): number {
  return Math.max(0, run.node_defs.findIndex((d) => d.id === id)) % NODE_TONES;
}
