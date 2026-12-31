/**
 * The handle on the frame of a bounded loop, where its « limit reached » edge
 * starts: pulled to a node or to End, it says where the loop goes when its laps
 * run out. For the pointer only: the menu « Out of laps » of the loop's panel does
 * the same with the keyboard, and a click on the handle opens that panel.
 */
import { useEffect, useRef, useState } from "react";
import { useReactFlow, useStoreApi } from "@xyflow/react";
import { TimerOff } from "lucide-react";
import { dropAnchor, anchorPoint, type AnchorRect } from "../../lib/anchorSide";
import { autoEdgeRoute } from "../../lib/edgeAutoRoute";
import { pathToSvg } from "../../lib/edgePath";
import { limitDeparture } from "../../lib/limitEdge";
import type { Point } from "../../lib/orthogonalRouter";
import { useWiringGridStep } from "../../hooks/useWiringGrid";
import { toast } from "../../shared/ui/toast";
import type { EditorPipelineDef } from "../model/pipeline";
import { outOfLapsRefusal, outOfLapsTarget } from "../model/outOfLaps";
import { selectActiveTabLocked, type EditState } from "../store/editState";
import { useEditStore } from "../store/editStore";

/** The card under the pointer. */
interface Aim {
  id: string;
  rect: AnchorRect;
  /** Why the loop cannot go there. */
  refused: string | null;
}

/** Below this travel, in pixels, a press is a click. */
const CLICK_TRAVEL = 3;

const activePipeline = (s: EditState): EditorPipelineDef | null =>
  s.openTabs.find((t) => t.id === s.activeTabId)?.pipeline ?? null;

/** The browser ends a pull with a click on what holds both of its ends: the canvas,
 *  which would drop the selection. */
function swallowNextClick() {
  const stop = (e: MouseEvent) => e.stopPropagation();
  window.addEventListener("click", stop, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", stop, { capture: true }), 0);
}

export default function LimitHandle({ regionId, frame }: { regionId: string; frame: AnchorRect }) {
  const pipeline = useEditStore(activePipeline);
  const locked = useEditStore(selectActiveTabLocked);
  const setSelection = useEditStore((s) => s.setSelection);
  const step = useWiringGridStep();
  const { screenToFlowPosition } = useReactFlow();
  const flow = useStoreApi();
  const [pull, setPull] = useState<{ at: Point; aim: Aim | null } | null>(null);
  const cancel = useRef<(() => void) | null>(null);
  useEffect(() => () => cancel.current?.(), []);

  const isBounded = pipeline?.loops?.some((r) => r.id === regionId && r.kind === "bounded");
  if (!pipeline || !isBounded || locked) return null;

  /** The card drawn at `at`, the topmost one when several are. */
  const aimAt = (at: Point): Aim | null => {
    const current = activePipeline(useEditStore.getState());
    if (!current) return null;
    const under = current.nodes.flatMap(({ id }) => {
      const node = flow.getState().nodeLookup.get(id);
      if (!node) return [];
      const { x, y } = node.internals.positionAbsolute;
      const rect = { x, y, width: node.measured.width ?? 0, height: node.measured.height ?? 0 };
      const isInside = at.x >= x && at.x <= x + rect.width && at.y >= y && at.y <= y + rect.height;
      return isInside ? [{ id, rect, z: node.internals.z }] : [];
    });
    if (under.length === 0) return null;
    const { id, rect } = under.reduce((top, card) => (card.z >= top.z ? card : top));
    return { id, rect, refused: outOfLapsRefusal(current, regionId, id) };
  };

  const drop = (at: Point) => {
    const aim = aimAt(at);
    if (!aim) return;
    if (aim.refused) {
      toast(aim.refused, "warning");
      return;
    }
    const anchor = dropAnchor(at, aim.rect);
    // As a drawn edge: `left`, where an edge lands by default, goes unsaid.
    const side = anchor.side === "left" ? {} : { target_side: anchor.side };
    useEditStore.getState().setOutOfLaps(regionId, aim.id, { ...side, target_anchor: anchor });
  };

  const startPull = (press: React.PointerEvent) => {
    if (press.button !== 0) return;
    press.preventDefault();
    press.stopPropagation();
    cancel.current?.();
    let isPulled = false;
    const at = (e: PointerEvent) => screenToFlowPosition({ x: e.clientX, y: e.clientY });
    const move = (e: PointerEvent) => {
      isPulled ||= Math.hypot(e.clientX - press.clientX, e.clientY - press.clientY) > CLICK_TRAVEL;
      if (isPulled) setPull({ at: at(e), aim: aimAt(at(e)) });
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", release);
      window.removeEventListener("pointercancel", stop);
      window.removeEventListener("keydown", escape, true);
      cancel.current = null;
      setPull(null);
    };
    const release = (e: PointerEvent) => {
      stop();
      if (!isPulled) return;
      swallowNextClick();
      drop(at(e));
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      stop();
      // The button is still down: its release ends nothing any more.
      window.addEventListener("pointerup", swallowNextClick, { once: true });
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", escape, true);
    cancel.current = stop;
  };

  const from = limitDeparture(frame);
  const isRefused = pull?.aim?.refused != null;
  return (
    <>
      {pull && (
        <svg className="cv-limit-pull" width={1} height={1} data-testid="limit-pull" data-refused={isRefused || undefined} aria-hidden>
          <path transform={`translate(${-frame.x} ${-frame.y})`} d={pathToSvg(pullPath(from, pull.at, pull.aim, frame, step))} />
        </svg>
      )}
      <button
        type="button"
        tabIndex={-1}
        className="nodrag nopan cv-limit-handle"
        data-testid="limit-handle"
        data-full={outOfLapsTarget(pipeline, regionId) !== null || pull !== null || undefined}
        style={{ left: from.x - frame.x, top: from.y - frame.y }}
        aria-label="Out of laps"
        title="Out of laps: pull to the node that comes next, or to End"
        onPointerDown={startPull}
        // The click goes on to the canvas, where Pipeline info gives way.
        onClick={() => setSelection({ kind: "region", id: null, regionId })}
      >
        <TimerOff size={12} strokeWidth={1.75} aria-hidden />
      </button>
    </>
  );
}

/** The dashed line: to the pointer, or, over a card it may go to, to where the edge will land. */
function pullPath(from: Point, at: Point, aim: Aim | null, frame: AnchorRect, step: number): Point[] {
  if (aim && !aim.refused) {
    const anchor = dropAnchor(at, aim.rect);
    return autoEdgeRoute({
      source: from,
      target: anchorPoint(aim.rect, anchor, anchor.side),
      sourceSide: "right",
      targetSide: anchor.side,
      sourceRect: frame,
      targetRect: aim.rect,
      obstacles: [],
      step,
    });
  }
  const middle = (from.x + at.x) / 2;
  return [from, { x: middle, y: from.y }, { x: middle, y: at.y }, at];
}
