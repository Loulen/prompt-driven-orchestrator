// The canvas side of a pipeline's bounded loop regions (ADR-0011 / #148): the
// layout and label of each region, and the xyflow nodes that draw it.
import type { Node } from "@xyflow/react";
import { EDGE_LABELS_ABOVE_NODES } from "./editEdgeDerivation";
import { regionFrameId } from "../../lib/limitEdge";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { RunState } from "../../shared/generated/RunState";
import type { EditorPipelineDef } from "../model/pipeline";
import type { Box } from "../../lib/compactLayout";
import { fallbackNodeSpot } from "../../lib/nodePlacement";
import { deriveRegionCost, parkedOn, regionCostText, type RegionCost } from "./loopRegionCost";
import { regionCurrentIter, regionMaxIter, regionMaxIterText } from "../model/loopRegionLap";
import { loopDecision, type LoopDecision } from "../model/loopDecision";

export { regionCurrentIter, regionLapText } from "../model/loopRegionLap";

/**
 * Layout + label for a bounded loop region (ADR-0011 / #148) rendered on the
 * canvas. The region is the named `loops:` entry — NOT a node. A region with
 * >= 2 members renders as a translucent box enclosing its members; a single-
 * member region renders as a compact badge on that member's card. The
 * `counterText` reads `max N` before a run and `i/N` once a run is live (where
 * `i` is the region-wide iteration, taken as the max `iter` across the member
 * nodes — the daemon stamps every member with the region iter for the lap).
 */
export interface LoopRegionLayout extends RegionCost {
  id: string;
  kind: LoopRegion["kind"];
  /** Region members that actually exist as nodes, in pipeline order. */
  memberIds: string[];
  /**
   * `↻` counter text, e.g. `max 3` (idle) or `2/3` (running). Rendered read-only
   * on the canvas; the raw bound is edited in the RegionInspector, not inline.
   */
  counterText: string;
  /**
   * True while the Run waits for a person on this region, out of laps or closed
   * by hand: never during its last lap, never after it left by its exit, never
   * together with « budget reached ».
   */
  exhausted: boolean;
  /** Translucent-box geometry. Present iff `kind` renders as a box (>= 2 members). */
  box: { x: number; y: number; width: number; height: number } | null;
  /** Single-member badge anchor (the member's id). Present iff exactly 1 member. */
  badgeMemberId: string | null;
}

/** A Run that waits for one of its loops: what the loop's buttons act on. */
export interface RegionDecision {
  run: RunState;
  loop: LoopDecision;
}

// The card's footprint (px) used to bound the region box around its members:
// the 208 px card with its meta grid (canvas.css `.cv-n`).
const CARD_W = 208;
const CARD_H = 66;
// Inset of the tinted box around the member extent. Leaves room above the
// members for the counter in the box's top-right corner.
const REGION_PAD = 20;
const REGION_PAD_TOP = 26;
// A parked region's block (`budget reached`, the buttons of a loop out of laps:
// 4 px off the bottom, canvas.css `.cv-region__block`) gets a band of its own
// under the cards, so it never covers one.
const REGION_BLOCK_BAND = 28;
const REGION_DECISION_BAND = 36;

/**
 * Derives the on-canvas layout for every bounded loop region in the pipeline.
 * Regions whose members are all missing (e.g. mid-edit deletion) are dropped.
 * `cards`: the drawn box of each member when it is not the detailed card (a
 * compact Run canvas); the region then wraps those.
 */
export function deriveLoopRegions(
  pipeline: EditorPipelineDef,
  runState: RunState | null | undefined,
  cards?: Readonly<Record<string, Box>>,
  /** The Run is edited for itself: its caps read the tab, edits included. */
  editingRun = false,
): LoopRegionLayout[] {
  const regions = pipeline.loops ?? [];
  const byId = new Map(pipeline.nodes.map((n) => [n.id, n]));
  // Where the canvas draws a node without a `view`: its rank in the document,
  // not in the region.
  const fallbackById = new Map(pipeline.nodes.map((n, i) => [n.id, fallbackNodeSpot(i)]));
  // A present run state means the region has executed and member iters are
  // meaningful (`i/N`); template editing passes `null` and renders `max N`.
  const live = runState != null;

  const layouts: LoopRegionLayout[] = [];
  for (const region of regions) {
    const members = region.members
      .map((id) => byId.get(id))
      .filter((n): n is NonNullable<typeof n> => n != null);
    if (members.length === 0) continue;

    // On a Run, the bound it applies: its override (a raise, or the laps
    // a Retry upstream granted, CORE-681), a `$var`'s value (CORE-624).
    const bound = { pipeline, run: runState, editing: editingRun };
    const maxText = regionMaxIterText(region, bound);
    // Region-wide current iter: the daemon stamps each member node with the
    // region's iteration, so the live lap is the max iter across members.
    const currentIter = runState ? regionCurrentIter(region, runState) : 0;
    const maxIter = regionMaxIter(region, bound);
    const maxNum = typeof maxIter === "number" ? maxIter : null;
    // A collection region (#151) never "exhausts" — the lap count is the
    // collection size, not a bounded cap. Idle shows the `over` driver.
    const isCollection = region.kind === "collection";
    // Out of laps is a PARK, not a lap count: the last lap reads `max/max` while
    // it runs, and so does a region that left by its exit. Only the daemon's park
    // on THIS region marks it (`region_exhausted`, or `region_ended_unrouted` once
    // closed by hand); a historical run without `awaiting_region_id` falls back to
    // the counter.
    const money = deriveRegionCost(region, pipeline, runState, currentIter, editingRun);
    const exhausted =
      !isCollection &&
      live &&
      !money.budgetReached &&
      (parkedOn(runState, "region_exhausted", region, maxNum != null && currentIter >= maxNum) ||
        parkedOn(runState, "region_ended_unrouted", region, false));
    // #453: on a live run the collection badge reads `laps/total`, where the
    // total is the region's RESOLVED size (`collection_states[id].total_items`),
    // not `max(iter)` across members. `max(iter)` is the last lap *reached*, so
    // a region wedged at lap 1 of 2 rendered exactly like a finished 1-item
    // region — the canvas contradicted nothing and the failure was invisible.
    // Without a projected state the region never fanned out (its producer still
    // runs, or its branch was not taken): no count, it reads its `over` driver,
    // even when its member has a lap, the one it was skipped at.
    const totalItems = live
      ? (runState?.collection_states?.[region.id]?.total_items ?? null)
      : null;
    const counterText = isCollection
      ? totalItems != null
        ? `${currentIter}/${totalItems} items`
        : region.over
          ? `over ${region.over}`
          : "items"
      : live
        ? `${currentIter}/${maxText}`
        : `max ${maxText}`;

    if (members.length === 1) {
      layouts.push({
        id: region.id,
        kind: region.kind,
        memberIds: members.map((n) => n.id),
        counterText,
        exhausted,
        ...money,
        box: null,
        badgeMemberId: members[0].id,
      });
      continue;
    }

    layouts.push({
      id: region.id,
      kind: region.kind,
      memberIds: members.map((n) => n.id),
      counterText,
      exhausted,
      ...money,
      badgeMemberId: null,
      box: frameAround(
        members.map((n) => {
          const card = cards?.[n.id];
          const { x, y } = card ?? n.view ?? fallbackById.get(n.id)!;
          return { x, y, w: card?.w ?? CARD_W, h: card?.h ?? CARD_H };
        }),
        blockBand({ exhausted, ...money }),
      ),
    });
  }
  return wrapInnerFrames(layouts);
}

type Frame = NonNullable<LoopRegionLayout["box"]>;

const blockBand = (r: Pick<LoopRegionLayout, "exhausted" | "budgetReached">) =>
  r.exhausted ? REGION_DECISION_BAND : r.budgetReached ? REGION_BLOCK_BAND : 0;

/** The frame around `cards`, with `band` more under them. */
function frameAround(cards: Box[], band: number): Frame {
  const x = Math.min(...cards.map((c) => c.x)) - REGION_PAD;
  const y = Math.min(...cards.map((c) => c.y)) - REGION_PAD_TOP;
  const right = Math.max(...cards.map((c) => c.x + c.w)) + REGION_PAD;
  const bottom = Math.max(...cards.map((c) => c.y + c.h)) + REGION_PAD + band;
  return { x, y, width: right - x, height: bottom - y };
}

/** A loop that holds all the members of another one goes round its frame too, the
 *  smallest first: their counters and their handles would be drawn in one place. */
function wrapInnerFrames(layouts: LoopRegionLayout[]): LoopRegionLayout[] {
  const frames = new Map<LoopRegionLayout, Frame>();
  for (const outer of [...layouts].sort((a, b) => a.memberIds.length - b.memberIds.length)) {
    if (!outer.box) continue;
    const inner = [...frames].filter(([r]) => r.memberIds.every((id) => outer.memberIds.includes(id)));
    const around = inner.map(([, f]) => frameAround([{ x: f.x, y: f.y, w: f.width, h: f.height }], blockBand(outer)));
    const all = [outer.box, ...around];
    const left = Math.min(...all.map((f) => f.x));
    const top = Math.min(...all.map((f) => f.y));
    frames.set(outer, {
      x: left,
      y: top,
      width: Math.max(...all.map((f) => f.x + f.width)) - left,
      height: Math.max(...all.map((f) => f.y + f.height)) - top,
    });
  }
  return layouts.map((r) => ({ ...r, box: frames.get(r) ?? null }));
}

/**
 * xyflow's `elevateNodesOnSelect` (on by default) adds `SELECTED_NODE_Z = 1000`
 * to whichever node is selected. Region chrome has to outrank even that: a
 * selected card overlapping the header is precisely when a user reaches for the
 * region, and anything ≤ 1000 would leave the header unreachable right then.
 */
const REGION_CHROME_Z = 1001;

/**
 * A region whose chrome asks for a click (« budget reached │ raise cap │ end
 * region », the buttons of a loop out of laps) also clears the
 * labels of edges drawn above the cards: an exit edge leaves the region right
 * where that block sits, and its condition pill would take the buttons' clicks.
 */
const REGION_ACTION_CHROME_Z = EDGE_LABELS_ABOVE_NODES + 1;

/** What the buttons of the loop `regionId` decide, `null` when the Run says not which loop it waits for. */
function decisionOn(pipeline: EditorPipelineDef, run: RunState, regionId: string): RegionDecision | null {
  const loop = loopDecision(pipeline, run, regionId);
  return loop?.waiting ? { run, loop } : null;
}

/**
 * Builds the decorative xyflow `loopRegion` nodes that back each box-form
 * bounded region (ADR-0011 / #148). TWO nodes per `>= 2`-member region; single-
 * member regions render as a badge on the member card (no box) and produce
 * neither.
 *
 * Neither node may intercept pointer events at the wrapper level: an edge whose
 * path crosses the box has to stay clickable/selectable (#167). xyflow gives
 * every node wrapper `pointer-events: all` whenever the canvas registers node
 * mouse handlers (it does, for the drag-highlight), so pinning the inner div to
 * `pointer-events: none` is not enough — the wrapper still swallows the click.
 * Both specs override the wrapper back to `none` via the node's own `style`
 * (xyflow spreads `node.style` AFTER its own `pointerEvents`, so this wins
 * without `!important`), and the individual chips opt back in.
 *
 * WHY TWO NODES (#455). The box must paint BEHIND the member cards; the header
 * and the buttons of a loop that waits for a person must sit ABOVE them. Those are opposed, and one node cannot do both: a
 * positioned wrapper with a numeric `z-index` IS a stacking context, so no
 * descendant of the `zIndex: 0` box can ever paint above a sibling card. With
 * the chrome inside the box, any node overlapping the header band stole its
 * clicks and the RegionInspector became unreachable. So: a `box` layer at
 * `zIndex: 0`, and a `chrome` layer at {@link REGION_CHROME_Z} covering the same
 * rectangle. `LoopRegionNode` renders one or the other on `data.layer`.
 *
 * Both keep `type: "loopRegion"` on purpose — every `n.type === "loopRegion"`
 * guard in `EditCanvas` (drag-stop, context menu, node click) then covers the
 * chrome for free instead of needing a parallel set of guards for a 5th type.
 */
export function buildLoopRegionNodes(
  pipeline: EditorPipelineDef,
  runState: RunState | null | undefined,
  cards?: Readonly<Record<string, Box>>,
  editingRun = false,
): Node[] {
  return deriveLoopRegions(pipeline, runState, cards, editingRun)
    .filter((r) => r.box != null)
    .flatMap((r) => {
      const position = { x: r.box!.x, y: r.box!.y };
      const chromeZ = r.budgetReached || r.exhausted ? REGION_ACTION_CHROME_Z : REGION_CHROME_Z;
      const data = {
        regionId: r.id,
        kind: r.kind,
        counterText: r.counterText,
        exhausted: r.exhausted,
        costText: regionCostText(r),
        costTitle: r.cost?.title ?? null,
        costWarn: r.costWarn,
        budgetReached: r.budgetReached,
        runId: runState?.run_id ?? null,
        // The Run and its loop, for the buttons of a loop out of laps.
        decision: r.exhausted && runState ? decisionOn(pipeline, runState, r.id) : null,
        // `raise cap` starts « Edit for this run » from the caps the Run applies.
        capSource: runState
          ? {
              region_max_cost_overrides: runState.region_max_cost_overrides,
              loop_costs: runState.loop_costs,
              variables: runState.variables,
            }
          : null,
        width: r.box!.width,
        height: r.box!.height,
      };
      const inert = {
        type: "loopRegion",
        position,
        draggable: false,
        selectable: false,
        connectable: false,
        focusable: false,
      } as const;
      return [
        {
          ...inert,
          id: regionFrameId(r.id),
          data: { ...data, layer: "box" as const },
          zIndex: 0,
          style: { zIndex: 0, pointerEvents: "none" },
        },
        {
          ...inert,
          id: `region-chrome-${r.id}`,
          data: { ...data, layer: "chrome" as const },
          zIndex: chromeZ,
          style: { zIndex: chromeZ, pointerEvents: "none" },
        },
      ];
    });
}
