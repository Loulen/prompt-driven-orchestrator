/**
 * The Mode Chat's thread over the whole Run (CONTEXT.md « Fil », CORE-489):
 * one section per (node, iteration) that started, in the order they started.
 * The nodes running alongside are sections like the others, placed at their
 * start. Pure: no store, no request.
 */
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { NodeType } from "../../shared/generated/NodeType";
import type { RunState } from "../../shared/generated/RunState";

/** One section of the thread: one iteration of one node. */
export interface ThreadSection {
  /** Stable while the Run goes on: `node/iter`. */
  key: string;
  nodeId: string;
  name: string;
  nodeType: NodeType;
  iter: number;
  status: NodeStatus;
  startedAt: string | null;
  completedAt: string | null;
  /** A person talks to this iteration. */
  interactive: boolean;
  /** Its session lives: the node's current iteration, running or waiting for someone, the Run not archived. */
  live: boolean;
  /** « Skipped. » and why, on a skipped iteration (`skippedText`). */
  skipped?: string;
}

/** The key of a node's iteration in the thread. */
export const sectionKey = (nodeId: string, iter: number) => `${nodeId}/${iter}`;

/** A status that says the iteration never started. */
const UNSTARTED: ReadonlySet<NodeStatus> = new Set(["pending", "waiting"]);

const time = (at: string | null) => {
  const t = at ? Date.parse(at) : Number.NaN;
  return Number.isNaN(t) ? null : t;
};

/**
 * The sections of the thread of `run`, oldest first: every iteration of a
 * work node that started (a script has no conversation; Start and End are
 * not nodes that talk). Sorted by their start; an iteration with no start
 * time goes last, and ties keep the pipeline's order, then the iteration's.
 */
export function threadSections(run: RunState): ThreadSection[] {
  const archived = run.status === "archived";
  const sections: (ThreadSection & { order: number })[] = [];
  let order = 0;
  for (const def of run.node_defs) {
    // Only an agent talks (a script has no session; the structural nodes none either).
    if (def.node_type && def.node_type !== "agent") continue;
    const node = run.nodes[def.id];
    if (!node) continue;
    const iterations =
      node.iterations && node.iterations.length > 0
        ? node.iterations
        : [{ iter: node.iter, status: node.status, started_at: node.started_at, completed_at: node.completed_at }];
    for (const it of iterations) {
      const current = it.iter === node.iter;
      // The node's own state is the freshest for its current iteration.
      const status = current ? node.status : it.status;
      if (UNSTARTED.has(status)) continue;
      sections.push({
        key: sectionKey(def.id, it.iter),
        nodeId: def.id,
        name: def.name || def.id,
        nodeType: def.node_type ?? "agent",
        iter: it.iter,
        status,
        startedAt: it.started_at ?? (current ? node.started_at : null),
        completedAt: it.completed_at ?? (current ? node.completed_at : null),
        interactive: "interactive" in it && it.interactive === true,
        live: current && !archived && (status === "running" || status === "awaiting_user"),
        order: order++,
      });
    }
  }
  // A section with no start sorts at the end, where it shows up last.
  const at = (s: ThreadSection) => time(s.startedAt) ?? Number.POSITIVE_INFINITY;
  sections.sort((a, b) => at(a) - at(b) || a.order - b.order);
  for (const s of sections) delete (s as Partial<typeof s>).order;
  return sections;
}

/** The last section of `nodeId` (its latest iteration in the thread), or `null`. */
export function lastSectionOf(sections: readonly ThreadSection[], nodeId: string): ThreadSection | null {
  for (let i = sections.length - 1; i >= 0; i--) if (sections[i].nodeId === nodeId) return sections[i];
  return null;
}

/** Where a section sits on screen, in the coordinates of the reading line. */
export interface SectionBox {
  key: string;
  top: number;
  bottom: number;
}

/**
 * The section the reading line crosses (the one on screen, which the Path
 * follows): the first whose box spans `line`; above every section, the first;
 * below them all, the last. `null` with no section.
 */
export function sectionAtLine(boxes: readonly SectionBox[], line: number): string | null {
  if (boxes.length === 0) return null;
  for (const b of boxes) if (b.top <= line && line < b.bottom) return b.key;
  if (line < boxes[0].top) return boxes[0].key;
  // Between two sections (a gap) or under them: the last one that started above the line.
  let last = boxes[0].key;
  for (const b of boxes) if (b.top <= line) last = b.key;
  return last;
}
