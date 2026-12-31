/** Why a node was skipped, in a sentence a person reads. */
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunBranches } from "../../shared/generated/RunBranches";
import type { RunState } from "../../shared/generated/RunState";
import { listed } from "../../shared/lib/listed";
import { branchesOfEdges, lapOf, readText } from "./branches";

/**
 * How the daemon opens the reason of a node no branch leads to
 * (`crates/pdo-run/src/domain/scheduler/pruning.rs`): the branches say it better.
 */
const NO_BRANCH_LEFT = "structurally unreachable";

const sentence = (text: string) => `${text[0].toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;

/** « The branch from Tester was not taken (verdict = PASS). », as the daemon judged it; `null` when it judged none so. */
function branchesNotTaken(
  run: RunState,
  nodeId: string,
  iter: number,
  edges: EdgeDef[],
  branches: RunBranches | null,
  loops: readonly LoopRegion[],
): string | null {
  const answers = branchesOfEdges(edges, branches);
  const untaken = new Map<string, LapBranch>();
  edges.forEach((edge, i) => {
    if (edge.target.node !== nodeId) return;
    const source = edge.source.node;
    // Inside their loop, the edge is read at the node's own lap; from outside it, at its latest.
    const together = loops.some((l) => l.members.includes(source) && l.members.includes(nodeId));
    const lap = lapOf(answers[i], together ? iter : undefined);
    if (lap?.outcome === "not_taken" && !untaken.has(source)) untaken.set(source, lap);
  });
  const names = [...untaken.keys()].map((id) => run.node_defs.find((d) => d.id === id)?.name || id);
  if (names.length === 0) return null;
  if (names.length > 1) return `The branches from ${listed(names)} were not taken.`;
  const read = readText([...untaken.values()][0]);
  return `The branch from ${names[0]} was not taken${read ? ` (${read})` : ""}.`;
}

/**
 * « Skipped. » and why. The daemon gives a reason for the node's last skip only
 * (a missing input, a person's words); a skip for lack of a branch, or at an
 * earlier lap, reads the branches the Run took.
 */
export function skippedText(
  run: RunState,
  nodeId: string,
  iter: number,
  { edges, branches, loops = [] }: { edges: EdgeDef[]; branches: RunBranches | null; loops?: readonly LoopRegion[] },
): string {
  const node = run.nodes[nodeId];
  const given = node?.iter === iter ? node.skip_reason : undefined;
  const why =
    given && !given.startsWith(NO_BRANCH_LEFT)
      ? sentence(given)
      : (branchesNotTaken(run, nodeId, iter, edges, branches, loops) ?? (given ? sentence(given) : ""));
  return `Skipped. ${why}`.trim();
}
