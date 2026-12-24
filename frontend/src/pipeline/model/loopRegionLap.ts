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
 * A region's lap on a Run: the lap the daemon tracks for it (`loop_states`), or
 * the max `iter` across its members (the daemon stamps every member with the
 * region's lap), whichever is higher; `0` before any ran. The tracked lap
 * counts while the members are reset: a Retry upstream of the loop opens its
 * next lap before any member runs again (CORE-681).
 */
export function regionCurrentIter(region: Pick<LoopRegion, "id" | "members">, runState: RunState): number {
  const members = region.members.reduce((max, id) => Math.max(max, runState.nodes[id]?.iter ?? 0), 0);
  return Math.max(members, runState.loop_states?.[region.id]?.current_iter ?? 0);
}

/**
 * The bound a region applies on a Run: its live `set_region_max_iter` override
 * (a raise by hand, or the next laps a Retry upstream of the loop granted,
 * CORE-681), else its declared `max_iter`. The scheduler reads the same.
 */
export function regionMaxIterOnRun(
  region: Pick<LoopRegion, "id" | "max_iter">,
  runState: RunState,
): LoopRegion["max_iter"] {
  return runState.region_max_iter_overrides?.[region.id] ?? region.max_iter;
}

/** A bounded region's lap over its bound, `4/5`, as its corner reads it on a Run. */
export function regionLapText(region: Pick<LoopRegion, "id" | "members" | "max_iter">, runState: RunState): string {
  return `${regionCurrentIter(region, runState)}/${regionMaxIterText(regionMaxIterOnRun(region, runState))}`;
}
