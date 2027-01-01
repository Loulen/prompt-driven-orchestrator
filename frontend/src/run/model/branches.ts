// The branches a Run took (CONTEXT.md « Conditions »): what the daemon answers,
// edge by edge and lap by lap, as the canvas, the panel of an edge and the Path
// say it. Nothing is deduced here from the state of a node.
import type { BranchReason } from "../../shared/generated/BranchReason";
import type { EdgeBranches } from "../../shared/generated/EdgeBranches";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { RunBranches } from "../../shared/generated/RunBranches";
import { primaryPort } from "../../lib/edgePorts";

/** How many laps the panel of an edge shows before the reader asks for the others. */
export const LAPS_SHOWN = 5;

const ends = (...parts: string[]) => parts.join("\u0000");

/**
 * The answer of each of `edges`, at the same place; `null` for one the daemon
 * does not know (drawn since). Paired by their two ends, in order among the
 * edges that share them: the pipeline on screen may have moved on.
 */
export function branchesOfEdges(edges: readonly EdgeDef[], branches: RunBranches | null): (EdgeBranches | null)[] {
  const answers = new Map<string, EdgeBranches[]>();
  for (const answer of branches?.edges ?? []) {
    const key = ends(answer.source_node, answer.source_ports[0] ?? "", answer.target_node, answer.target_port);
    answers.set(key, [...(answers.get(key) ?? []), answer]);
  }
  return edges.map((edge) => {
    const key = ends(edge.source.node, primaryPort(edge.source), edge.target.node, edge.target.port);
    return answers.get(key)?.shift() ?? null;
  });
}

/** The answer at the lap `iter`, the latest one without it, or out of a loop. */
export function lapOf(branch: EdgeBranches | null, iter?: number): LapBranch | null {
  const latest = branch?.laps[0] ?? null;
  if (iter === undefined || latest?.lap == null) return latest;
  return branch?.laps.find((l) => l.lap === iter) ?? null;
}

/** « taken », « taken, forced », « not taken »… */
export function outcomeText(lap: LapBranch): string {
  switch (lap.outcome) {
    case "taken":
      return lap.forced ? "taken, forced" : "taken";
    case "not_taken":
      return "not taken";
    case "pending":
      return "not judged yet";
    case "unknown":
      return "cannot be judged";
  }
}

const REASON_TEXT: Record<BranchReason, string> = {
  no_lap_left: "no lap left",
  loop_closed: "loop closed",
  cost_cap: "cost cap reached",
  missing_output: "its output is gone",
  pipeline_changed: "the pipeline changed since",
};

/** What the condition read, and why the edge led nowhere: « verdict = FAIL, no lap left ». */
export function readText(lap: LapBranch): string {
  const values = lap.read.map(({ field, value }) => (value === null ? `${field} not set` : `${field} = ${value}`));
  return [...values, ...(lap.reason ? [REASON_TEXT[lap.reason]] : [])].join(", ");
}

/** « Docs », « Docs and Lint », « Docs, Lint and Build ». */
function listed(names: readonly string[]): string {
  if (names.length < 2) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** « Taken, Ship waits for Docs »; `null` when the target of the edge waits for nobody. */
export function waitText(branch: EdgeBranches, nameOf: (id: string) => string): string | null {
  if (branch.waits_for.length === 0) return null;
  return `Taken, ${nameOf(branch.target_node)} waits for ${listed(branch.waits_for.map(nameOf))}`;
}
