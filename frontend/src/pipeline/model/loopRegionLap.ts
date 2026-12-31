// A bounded loop region's lap on a Run (ADR-0011 / #148), as the canvas's corner and
// the Mode Chat's counters read it (CORE-484).
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { NodeState } from "../../shared/generated/NodeState";
import type { RunState } from "../../shared/generated/RunState";
import { runVariableValue, type WithVariables } from "./runVariables";

/**
 * Where a region's bound is read on a Run: the pipeline that declares its
 * variables, the Run, and whether the Run is edited for itself (its tab is then
 * what the bound reads, edits included).
 */
export interface RegionBound {
  pipeline?: WithVariables | null;
  run?: Pick<RunState, "variables" | "region_max_iter_overrides" | "loop_states"> | null;
  editing?: boolean;
}

type BoundedRegion = Pick<LoopRegion, "id" | "max_iter">;

/**
 * The bound a region applies, as the daemon reads it (`effective_region_max_iter`).
 * Off a Run: the declared `max_iter`, a `$var` as written. On a followed Run:
 * the live `set_region_max_iter` override (a raise by hand, or the laps a Retry
 * upstream of the loop granted, CORE-681), else the declared bound with a
 * `$var` resolved from the Run's variables, else the bound the daemon wrote on
 * the region's last lap. Edited for this run: the tab's bound, a `$var`
 * resolved. A `$var` nothing resolves stays as written, never a guessed number.
 */
export function regionMaxIter(region: BoundedRegion, bound?: RegionBound): number | string | null {
  const declared = region.max_iter ?? null;
  const run = bound?.run;
  if (!run) return declared;
  const followed = !bound.editing;
  const override = run.region_max_iter_overrides?.[region.id];
  if (followed && override != null) return override;
  if (typeof declared !== "string" || !declared.startsWith("$")) return declared;
  const value = runVariableValue(declared.slice(1), bound.pipeline, run);
  if (typeof value === "number" && Number.isInteger(value)) return value;
  const served = followed ? run.loop_states?.[region.id]?.max_iter : undefined;
  return served ?? declared;
}

/** The bound as text: `∞` when there is none, a `$var` verbatim when it does not resolve. */
export function regionMaxIterText(region: BoundedRegion, bound?: RegionBound): string {
  const maxIter = regionMaxIter(region, bound);
  return maxIter == null ? "∞" : String(maxIter);
}

/**
 * The latest lap `node` reached. The node of a collection speaks for one of its
 * items, not always the latest (CORE-676): its laps say how far it went, but one
 * that waits for its first session slot.
 */
function latestLapReached(node: NodeState | undefined): number {
  const started = (node?.iterations ?? []).filter((lap) => lap.status !== "waiting" || lap.started_at != null);
  return started.reduce((max, lap) => Math.max(max, lap.iter), node?.iter ?? 0);
}

/**
 * A region's lap on a Run: the lap the daemon tracks for it (`loop_states`), or
 * the latest lap its members reached (the daemon stamps every member with the
 * region's lap), whichever is higher; `0` before any ran. The tracked lap
 * counts while the members are reset: a Retry upstream of the loop opens its
 * next lap before any member runs again (CORE-681).
 */
export function regionCurrentIter(region: Pick<LoopRegion, "id" | "members">, runState: RunState): number {
  const members = region.members.reduce((max, id) => Math.max(max, latestLapReached(runState.nodes[id])), 0);
  return Math.max(members, runState.loop_states?.[region.id]?.current_iter ?? 0);
}

/**
 * A bounded region's lap over its bound, `4/5`, as its corner reads it on a
 * followed Run. `pipeline`: what resolves a `$var` bound left on its default.
 */
export function regionLapText(
  region: Pick<LoopRegion, "id" | "members" | "max_iter">,
  runState: RunState,
  pipeline?: WithVariables | null,
): string {
  return `${regionCurrentIter(region, runState)}/${regionMaxIterText(region, { pipeline, run: runState })}`;
}
