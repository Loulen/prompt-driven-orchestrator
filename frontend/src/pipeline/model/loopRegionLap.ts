// A bounded loop region's lap on a Run (ADR-0011 / #148), as the canvas's corner and
// the Mode Chat's counters read it (CORE-484).
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunState } from "../../shared/generated/RunState";

export function regionMaxIterText(maxIter: LoopRegion["max_iter"]): string {
  if (maxIter == null) return "∞";
  // A `$var` reference (string) is shown verbatim; a number is shown as-is.
  return String(maxIter);
}

/**
 * A region's lap on a Run: the max `iter` across its members (the daemon
 * stamps every member with the region's lap), `0` before any ran.
 */
export function regionCurrentIter(region: Pick<LoopRegion, "members">, runState: RunState): number {
  return region.members.reduce((max, id) => Math.max(max, runState.nodes[id]?.iter ?? 0), 0);
}

/** A bounded region's lap over its bound, `4/5`, as its corner reads it on a Run. */
export function regionLapText(region: Pick<LoopRegion, "members" | "max_iter">, runState: RunState): string {
  return `${regionCurrentIter(region, runState)}/${regionMaxIterText(region.max_iter)}`;
}
