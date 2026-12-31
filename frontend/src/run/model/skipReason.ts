/** Why a node was skipped, in a sentence a person reads. */
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunBranches } from "../../shared/generated/RunBranches";
import type { RunState } from "../../shared/generated/RunState";
import { emergentInputs } from "../../lib/edgePorts";
import { listed } from "../../shared/lib/listed";
import { branchesOfEdges, lapOf, readText } from "./branches";

/**
 * How the daemon opens the reason of a node no branch leads to
 * (`crates/pdo-run/src/domain/scheduler/pruning.rs`): the branches say it better.
 */
const NO_BRANCH_LEFT = "structurally unreachable";

/** How it opens the reason of one whose required input can no longer arrive
 *  (`scheduler/required_input.rs`), and the name of that input. */
const REQUIRED_INPUT = /^required input '(.+)' of '/;

const sentence = (text: string) => `${text[0].toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;

/** « the branch from Tester was not taken (verdict = PASS) », as the daemon judged it, among those that
 *  bring `input` when it is given; `null` when it judged none so. */
function branchesNotTaken(
  run: RunState,
  nodeId: string,
  iter: number,
  edges: EdgeDef[],
  branches: RunBranches | null,
  loops: readonly LoopRegion[],
  input?: string,
): string | null {
  const answers = branchesOfEdges(edges, branches);
  const untaken = new Map<string, LapBranch>();
  edges.forEach((edge, i) => {
    if (edge.target.node !== nodeId) return;
    if (input !== undefined && !emergentInputs(edge).some((i) => i.input === input)) return;
    const source = edge.source.node;
    // Inside their loop, the edge is read at the node's own lap; from outside it, at its latest.
    const together = loops.some((l) => l.members.includes(source) && l.members.includes(nodeId));
    const lap = lapOf(answers[i], together ? iter : undefined);
    if (lap?.outcome === "not_taken" && !untaken.has(source)) untaken.set(source, lap);
  });
  const names = [...untaken.keys()].map((id) => run.node_defs.find((d) => d.id === id)?.name || id);
  if (names.length === 0) return null;
  if (names.length > 1) return `the branches from ${listed(names)} were not taken`;
  const read = readText([...untaken.values()][0]);
  return `the branch from ${names[0]} was not taken${read ? ` (${read})` : ""}`;
}

/** What a skip is read from, beside the Run: the edges on screen and the branches the Run took. */
export interface SkipContext {
  edges: EdgeDef[];
  branches: RunBranches | null;
  loops?: readonly LoopRegion[];
}

/**
 * Why `nodeId` was skipped at `iter`; empty when nothing says it. The daemon gives a
 * reason for the node's last skip only (a missing input, a person's words); the branch
 * that brought nothing, or a skip at an earlier lap, is read in the branches the Run took.
 */
export function skipReason(run: RunState, nodeId: string, iter: number, { edges, branches, loops = [] }: SkipContext): string {
  const node = run.nodes[nodeId];
  const given = node?.iter === iter ? node.skip_reason : undefined;
  const input = given?.match(REQUIRED_INPUT)?.[1];
  const isPersonal = given && input === undefined && !given.startsWith(NO_BRANCH_LEFT);
  const untaken = isPersonal ? null : branchesNotTaken(run, nodeId, iter, edges, branches, loops, input);
  if (untaken) return sentence(input === undefined ? untaken : `required input "${input}" never comes: ${untaken}`);
  return given ? sentence(given) : "";
}

/** « Skipped. » and why. */
export function skippedText(run: RunState, nodeId: string, iter: number, context: SkipContext): string {
  return `Skipped. ${skipReason(run, nodeId, iter, context)}`.trim();
}
