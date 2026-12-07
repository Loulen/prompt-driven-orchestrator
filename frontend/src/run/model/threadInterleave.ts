/**
 * The Mode Chat's thread with the nodes running alongside (CONTEXT.md « Fil »,
 * CORE-482): their rows slot in at their time among the current node's, each
 * run of rows of one node under one label. Pure: no store, no request.
 */
import type { ThreadItem } from "./conversation";

/** The rows of a node running alongside, oldest first. */
export interface NodeFeed {
  nodeId: string;
  items: readonly ThreadItem[];
}

/** A row of the interleaved thread: the current node's, or a run of another node's. */
export type InterleavedRow =
  | { kind: "own"; item: ThreadItem }
  | { kind: "node"; key: string; nodeId: string; items: ThreadItem[] };

const time = (at: string | undefined): number | null => {
  if (!at) return null;
  const t = Date.parse(at);
  return Number.isNaN(t) ? null : t;
};

/**
 * `own` and the `feeds` merged by time. A row with no time takes the time of
 * the row before it in its own list; the current node's rows before any time
 * come first, another node's rows with no time at all come last (where the
 * thread showed them before). Ties keep the current node's row first.
 */
export function interleave(own: readonly ThreadItem[], feeds: readonly NodeFeed[]): InterleavedRow[] {
  type Timed = { t: number; order: number; nodeId: string | null; item: ThreadItem };
  const timed: Timed[] = [];
  let order = 0;
  let last = Number.NEGATIVE_INFINITY;
  for (const item of own) {
    // A list keeps its own order: a time going backwards (clock skew) never reorders it.
    last = Math.max(last, time(item.at) ?? last);
    timed.push({ t: last, order: order++, nodeId: null, item });
  }
  for (const feed of feeds) {
    let prev = Number.POSITIVE_INFINITY;
    let seen = false;
    for (const item of feed.items) {
      const t = time(item.at);
      if (t !== null) {
        prev = seen ? Math.max(prev, t) : t;
        seen = true;
      }
      timed.push({ t: seen ? prev : Number.POSITIVE_INFINITY, order: order++, nodeId: feed.nodeId, item });
    }
  }
  timed.sort((a, b) => a.t - b.t || (a.nodeId === null ? 0 : 1) - (b.nodeId === null ? 0 : 1) || a.order - b.order);
  const rows: InterleavedRow[] = [];
  // A run is keyed by its node and its rank among that node's runs: a row appended never remounts the runs before it.
  const runs = new Map<string, number>();
  for (const x of timed) {
    if (x.nodeId === null) {
      rows.push({ kind: "own", item: x.item });
      continue;
    }
    const prev = rows[rows.length - 1];
    if (prev?.kind === "node" && prev.nodeId === x.nodeId) prev.items.push(x.item);
    else {
      const rank = runs.get(x.nodeId) ?? 0;
      runs.set(x.nodeId, rank + 1);
      rows.push({ kind: "node", key: `${x.nodeId}#${rank}`, nodeId: x.nodeId, items: [x.item] });
    }
  }
  return rows;
}
