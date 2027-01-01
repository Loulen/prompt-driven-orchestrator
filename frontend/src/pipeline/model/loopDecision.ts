/**
 * What a person decides of a bounded loop that waits for them, out of laps or
 * closed by hand: its laps, the exits that were not followed, what its last lap
 * ended on, and the sentence that says what a decision did. Pure: the banner,
 * the canvas and the loop panel draw it.
 */
import type { RunState } from "../../shared/generated/RunState";
import type { CommandAnswer } from "../../run/api/commands";
import { isLiveRun } from "../../run/model/runStatus";
import { listed } from "../../shared/lib/listed";
import type { ToastKind } from "../../shared/ui/toast";
import type { EditorPipelineDef } from "./pipeline";
import { regionCurrentIter, regionMaxIter } from "./loopRegionLap";

/** Why « Add laps… » is greyed on a loop closed by hand. */
export const CLOSED_LOOP = "This loop was closed: it takes no more laps";

const DECISION_PARKS: ReadonlySet<string> = new Set(["region_exhausted", "region_ended_unrouted"]);

/** One way out of the loop: a node outside it, or End, that an edge of the loop leads to. */
export interface LoopExit {
  target: string;
  name: string;
  /** The first edge toward it, in the pipeline's `edges`. */
  edgeIndex: number;
}

export interface LoopDecision {
  regionId: string;
  /** Its members by name: « Implementer and Tester ». */
  name: string;
  /** The lap it is on. */
  lap: number;
  /** The laps it may run on this Run; `null` when nothing tells. */
  cap: number | null;
  /** Closed by hand: only its exits are left. */
  closed: boolean;
  /** The Run waits for this loop. */
  waiting: boolean;
  exits: LoopExit[];
  /** « verdict = FAIL », `null` when the daemon says none. */
  verdict: string | null;
}

/** The loop the Run is out of laps on, or that was closed with no exit to follow; `null` otherwise. */
export function loopAwaitingDecision(run: RunState | null | undefined): string | null {
  if (run?.status !== "awaiting_user" || !DECISION_PARKS.has(run.awaiting_reason_code ?? "")) return null;
  return run.awaiting_region_id ?? null;
}

/** A node's name as the canvas shows it; its id when the pipeline no longer has it. */
export function nodeNamed(id: string, pipeline: EditorPipelineDef | null | undefined, run?: RunState | null): string {
  const node = pipeline?.nodes.find((n) => n.id === id) ?? run?.node_defs?.find((n) => n.id === id);
  return node?.name || id;
}

/**
 * The bounded loop `regionId` of `pipeline` on `run`; `null` when the pipeline
 * has no such loop. `unsaved`: the pipeline holds edits the Run does not apply
 * yet, so the number of laps it declares tells nothing.
 */
export function loopDecision(
  pipeline: EditorPipelineDef | null | undefined,
  run: RunState,
  regionId: string | null,
  unsaved = false,
): LoopDecision | null {
  const region = pipeline?.loops?.find((r) => r.id === regionId && r.kind === "bounded");
  if (!pipeline || !region) return null;
  const members = new Set(region.members);
  const exits: LoopExit[] = [];
  pipeline.edges.forEach((edge, edgeIndex) => {
    const target = edge.target.node;
    if (!members.has(edge.source.node) || members.has(target)) return;
    // No route starts a node that runs on demand (ADR-0086).
    if (exits.some((e) => e.target === target) || pipeline.nodes.find((n) => n.id === target)?.on_demand) return;
    exits.push({ target, name: nodeNamed(target, pipeline, run), edgeIndex });
  });
  const waiting = loopAwaitingDecision(run) === region.id;
  const verdict = waiting ? Object.entries(run.awaiting_verdict ?? {}).map(([k, v]) => `${k} = ${v}`) : [];
  const lap = regionCurrentIter(region, run);
  const cap = unsaved ? run.region_max_iter_overrides?.[region.id] : regionMaxIter(region, { pipeline, run });
  return {
    regionId: region.id,
    name: listed(region.members.map((id) => nodeNamed(id, pipeline, run))),
    lap,
    // Out of laps, it ran them all.
    cap: typeof cap === "number" ? cap : waiting ? lap : null,
    closed: run.loop_states?.[region.id]?.done === true,
    waiting,
    exits,
    verdict: verdict.length > 0 ? verdict.join(", ") : null,
  };
}

/** Whether laps can be given: a lap has started, on a Run that is not finished. */
export function takesLaps(run: RunState, loop: LoopDecision): boolean {
  return isLiveRun(run.status) && loop.lap > 0;
}

/** The lap the loop may reach with `laps` more, as the daemon counts it; `null` when its cap is unknown. */
export function lapReached(loop: Pick<LoopDecision, "lap" | "cap">, laps: number): number | null {
  return loop.cap === null ? null : Math.max(loop.cap, loop.lap) + laps;
}

/** The laps typed: a whole number from 1, else `null`. */
export function lapsTyped(text: string): number | null {
  const laps = /^\d+$/.test(text.trim()) ? Number(text) : 0;
  return laps >= 1 && Number.isSafeInteger(laps) ? laps : null;
}

/** What a decision did, for its notification. */
export interface Outcome {
  text: string;
  kind: ToastKind;
}

type Named = (id: string) => string;

/** The nodes started, by lap: « Implementer started, lap 6 ». A first lap goes unsaid. */
function started(spawned: NonNullable<CommandAnswer["spawned"]>, named: Named): string {
  const byLap = new Map<number, string[]>();
  for (const { node_id, iter } of spawned) byLap.set(iter, [...(byLap.get(iter) ?? []), named(node_id)]);
  const parts = [...byLap].map(([lap, names]) => `${listed(names)} started${lap > 1 ? `, lap ${lap}` : ""}`);
  return parts.join("; ");
}

function outcome(answer: CommandAnswer, named: Named, waiter: string | null): Outcome {
  const { spawned, waits_for: awaited, reason, run_status: status } = answer;
  if (spawned?.length) return { text: started(spawned, named), kind: "success" };
  if (awaited?.length) return { text: `${waiter ?? "The run"} waits for ${listed(awaited.map(named))}`, kind: "info" };
  if (status === "completed" && !answer.noop) return { text: "Run completed", kind: "success" };
  const why = !reason || reason === "no eligible spawn" ? "no node is ready to start" : reason;
  return { text: `Nothing started: ${why}`, kind: "warning" };
}

/** What `laps` more did: the lap that started, or how far a loop at work may now go. */
export function lapsOutcome(answer: CommandAnswer, loop: LoopDecision, laps: number, named: Named): Outcome {
  if (!loop.waiting && !loop.closed && !answer.spawned?.length) {
    const reached = lapReached(loop, laps);
    return { text: `${loop.name}: ${reached === null ? addedLaps(laps) : `up to lap ${reached}`}`, kind: "success" };
  }
  return outcome(answer, named, null);
}

/** What the route forced to `exit` did. */
export function routeOutcome(answer: CommandAnswer, exit: Pick<LoopExit, "name">, named: Named): Outcome {
  return outcome(answer, named, exit.name);
}

/**
 * Why the route to `exit` is refused once the nodes `ran` after it already ran,
 * the reason first, and the gesture left.
 */
export function routeTooLate(ran: string[], exit: Pick<LoopExit, "name">, named: Named): string {
  return `${listed(ran.map(named))} already ran: the run cannot continue to ${exit.name}. To run ${exit.name}, use its\u00a0▶.`;
}

/** « 1 lap », « 3 laps ». */
export function addedLaps(laps: number): string {
  return `${laps} ${laps === 1 ? "lap" : "laps"} more`;
}
