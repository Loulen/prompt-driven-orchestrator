import type { RunState } from "../../shared/generated/RunState";
import { landingNode } from "./orchestration";

/**
 * The node whose conversation the Mode Chat shows (CONTEXT.md « Mode Chat »,
 * « Nœud courant »): the node of the Sélection (the address names it, or a
 * click chose it, started or not); else the one that needs a look (the landing node: waiting
 * for someone, failed, running); else the last node that started; else the
 * first. `null` for a Run without a node.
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
  const landing = landingNode(run);
  if (landing) return landing;
  const ids = run.node_defs.map((d) => d.id);
  const started = ids.filter(
    (id) => run.nodes[id] && run.nodes[id].status !== "pending",
  );
  return started[started.length - 1] ?? ids[0] ?? null;
}
