/**
 * CORE-378 — when a Run last moved, read from its state: the latest of its own
 * start and end and of its nodes' (and their iterations') starts and ends.
 * The Last activity of its Info tab, the same instant its row says.
 */
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { RunState } from "../../shared/generated/RunState";

export function runLastActivity(run: Pick<RunState, "started_at" | "completed_at" | "nodes">): string | null {
  let latest: { t: number; at: string } | null = null;
  const consider = (at: string | null | undefined) => {
    if (!at) return;
    const t = Date.parse(at);
    if (Number.isNaN(t)) return;
    if (!latest || t > latest.t) latest = { t, at };
  };
  consider(run.started_at);
  consider(run.completed_at);
  for (const node of Object.values(run.nodes ?? {})) {
    consider(node.started_at);
    consider(node.completed_at);
    for (const it of node.iterations ?? []) {
      consider(it.started_at);
      consider(it.completed_at);
    }
  }
  return (latest as { t: number; at: string } | null)?.at ?? null;
}

/**
 * When a Run of the list last moved: its last activity, else its end, else its
 * start. The date its row says.
 */
export function lastActivityOf(run: Pick<RunListEntry, "last_activity_at" | "completed_at" | "started_at">): string | null {
  return run.last_activity_at ?? run.completed_at ?? run.started_at ?? null;
}
