import { useMemo } from "react";
import type { Point } from "../../lib/orthogonalRouter";
import { pathMidpoint } from "../../lib/edgePath";
import {
  acrossFromPill,
  conditionPillPlacement,
  conditionPillRect,
  conditionPillSpot,
  LIMIT_PILL_ORDER,
} from "../../lib/edgeLabels";
import { twinPillSpot } from "../../lib/edgeTwins";
import { pillText } from "./editEdgeDerivation";
import type { OrthogonalEdgeData } from "./OrthogonalEdge";
import { usePillsToAvoid, usePlacedPill } from "./placedPills";
import type { EdgeRoute } from "./useEdgeRoute";

/**
 * The condition pill of an edge: its text, where it sits and how wide it may grow, and
 * where a second label goes (`secondAt`).
 *
 * It is anchored at the path's arc-length midpoint (#176) — the median vertex drifts
 * off-center on unbalanced routes and stacks sibling pills on shared bends — nudged
 * clear of the stroke (#845), because a pill straddling a straight edge sits exactly on
 * the midpoint segment handle and eats the pointer events that handle needs. A spot that
 * covers another pill or a card moves along the wire. A dragged pill overrides all of it.
 */
export function useConditionPill(data: OrthogonalEdgeData | undefined, { points, lanes, cards, targetPt }: EdgeRoute) {
  const { otherPinnedPills, twins = null, isLimit = false, edgeIndex = -1 } = data ?? {};
  const pinned = data?.conditionLabelPos ?? null;
  const text = pillText(data?.label, data?.forced);
  // The icon of a « limit reached » pill takes the room of two characters.
  const room = isLimit ? `${text}  ` : text;
  const placed = usePillsToAvoid(edgeIndex, isLimit);
  const spot = useMemo(() => {
    if (!room) return null;
    const taken = [...(otherPinnedPills ?? []).map((p) => conditionPillRect(p, cards, p.label)), ...placed];
    return twins
      ? twinPillSpot(lanes, twins, cards, room, taken)
      : conditionPillSpot(points, cards, room, taken, isLimit ? LIMIT_PILL_ORDER : undefined);
  }, [room, otherPinnedPills, placed, points, cards, twins, lanes, isLimit]);
  const mid: Point = pathMidpoint(points) ?? targetPt;
  const at: Point = pinned ?? spot?.at ?? mid;
  usePlacedPill(edgeIndex, isLimit, text ? conditionPillRect(at, cards, room) : null);
  // Never wider than the room between the cards on its line: a long condition on a short
  // edge ellipsizes instead of covering a card's title; one dropped against a card slides.
  const { x, maxWidth } = conditionPillPlacement(at, cards, room);
  // On the wire, as in the design; across it from the condition pill, if any.
  const secondAt: Point = spot ? acrossFromPill(points, spot) : mid;
  return { text, x, y: at.y, maxWidth, secondAt };
}
