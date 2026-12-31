import { useCallback, useMemo } from "react";
import {
  BaseEdge,
  EdgeLabelRenderer,
  useReactFlow,
  type EdgeProps,
  type Edge,
} from "@xyflow/react";
import { TimerOff } from "lucide-react";
import type { Point } from "../../lib/orthogonalRouter";
import { arrowChevron, pathMidpoint, pathToSvg, roundedPathToSvg, segHandleStyle } from "../../lib/edgePath";
import {
  acrossFromPill,
  conditionPillPlacement,
  conditionPillRect,
  conditionPillSpot,
  LIMIT_PILL_ORDER,
  departureHeading,
  outputLabelPlacement,
} from "../../lib/edgeLabels";
import { twinPillSpot, type EdgeTwins } from "../../lib/edgeTwins";
import { useEditStore } from "../store/editStore";
import { storedEdgePatch, useCanvasShift } from "../store/canvasShift";
import { selectActiveTabLocked } from "../store/editState";
import type { EdgeAnchor } from "../../shared/generated/EdgeAnchor";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EdgeWaypoint } from "../../shared/generated/EdgeWaypoint";
import type { PortSide } from "../../shared/generated/PortSide";
import { EDGE_LABELS_ABOVE_NODES, EDGE_LABELS_UNDER_NODES, pillText as textOfPill } from "./editEdgeDerivation";
import { useEdgeRoute } from "./useEdgeRoute";
import BrokenEdgeLabel from "./BrokenEdgeLabel";
import { useSegmentDrag } from "./useSegmentDrag";

export interface OrthogonalEdgeData extends Record<string, unknown> {
  edgeIndex: number;
  mode?: "auto" | "manual" | null;
  waypoints?: EdgeWaypoint[] | null;
  /**
   * The target card side the incoming arrow anchors on (#168). Layout, mirrors
   * `EdgeDef.target_side`. xyflow already derives the arrival geometry from the
   * bound side-handle's `Position`, so this is carried mainly for inspection and
   * round-tripping; the route arrives from this side, not always the left.
   */
  targetSide?: PortSide;
  /** The side the wire leaves its source by (#844): the anchor's side, else the
   *  carried output's declared side. Absent ⇒ `right`. */
  sourceSide?: PortSide;
  /** Where on the source card's border the wire leaves (#844). Absent ⇒ the
   *  middle of the departure side. */
  sourceAnchor?: EdgeAnchor | null;
  /** Where on the target card's side the arrow lands (#844). Absent ⇒ the middle
   *  of `targetSide`. */
  targetAnchor?: EdgeAnchor | null;
  isConditional: boolean;
  isElse: boolean;
  /** `limit: true`: followed when its loop asks for one more lap and has none left. */
  isLimit?: boolean;
  /** The frame of that loop, which the edge leaves from; absent ⇒ its source card. */
  frameId?: string | null;
  label?: string;
  /** On a Run, what its latest lap did with the edge; absent while it is not judged. */
  branch?: "taken" | "not_taken";
  /** That lap took it by a route forced by hand: the pill says so. */
  forced?: boolean;
  /** The `when:` is not a mapping of predicates: it never fires (the daemon's
   *  warning), and the pill says so. */
  whenNeverFires?: boolean;
  strokeColor: string;
  dashed: boolean;
  /** The outputs this edge carries (ADR-0073 / #843) — one canvas label each. */
  ports?: string[];
  /** Resolved `show_output_labels` (#845): the per-edge toggle, else the
   *  count-derived default. Absent ⇒ off (an edge with no carried port to name). */
  showOutputLabels?: boolean;
  /** Pinned absolute positions of the output labels, keyed by port (#845). */
  outputLabelPos?: Record<string, EdgeWaypoint> | null;
  /** Pinned absolute position of the condition pill (#845). */
  conditionLabelPos?: EdgeWaypoint | null;
  /** The pinned condition pills of the other edges: this edge's unpinned pill
   *  keeps off them. */
  otherPinnedPills?: { x: number; y: number; label: string }[];
  /** The edges the router would draw over this one, itself included. */
  twins?: EdgeTwins | null;
  /** First placement slot of this edge's output labels (#845): non-zero when
   *  an earlier edge leaves from the same point, so the two sets don't stack. */
  outputLabelSlot?: number;
  /** `below_nodes` (#845): the edge — and so its labels and handles — draws
   *  under the node cards. */
  belowNodes?: boolean;
  /** CORE-88: the carried ports its source no longer declares. Non-empty ⇒ the
   *  edge is « cassé »: red, dashed, named, and deletable from the canvas. */
  missingPorts?: string[];
}

/**
 * Orthogonal (right-angle) edge with manual-waypoint shaping (#154, design screen
 * 14) on the wiring grid (#844 / ADR-0072). Auto edges pathfind around other nodes
 * via `routeOrthogonal`, are snapped onto the lattice, and re-route for free when a
 * node moves. Selecting the edge reveals perpendicular-only segment handles (#178)
 * that snap to the grid — Shift frees them, neighbours are never re-snapped, and a
 * drag that aligns two segments merges the waypoint between them on release. The
 * reset back to auto lives in the edge detail panel.
 */
export default function OrthogonalEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  source,
  target,
  sourcePosition,
  data,
}: EdgeProps<Edge<OrthogonalEdgeData>>) {
  const updateEdge = useEditStore((s) => s.updateEdge);
  const deleteEdge = useEditStore((s) => s.deleteEdge);
  // Selection drives the stroke color (#177). The store is the source of truth
  // the edge detail panel keys off, so reading it here (mirroring `EditNode`'s
  // own `isSelected` derivation) keeps the orange stroke and the open panel in
  // lockstep — and the store guarantees a single selection, so at most one edge
  // is orange at a time. It survives edge re-derivation too, unlike xyflow's
  // transient per-element `selected` flag, which is reset when edges are rebuilt.
  const selection = useEditStore((s) => s.selection);
  const setSelection = useEditStore((s) => s.setSelection);
  // ADR-0085: a Run followed in « pilotage » offers no route or label drag; a
  // click on a label still selects the edge.
  const locked = useEditStore(selectActiveTabLocked);
  const { screenToFlowPosition } = useReactFlow();

  const route = useEdgeRoute(source, target, sourceX, sourceY, targetX, targetY, data);
  const { points, handles, targetPt, lanes } = route;
  // Right angles with rounded corners, an open chevron at the arrival.
  const d = roundedPathToSvg(points, 8);
  const chevron = arrowChevron(points);

  const edgeIndex = data?.edgeIndex;
  const onHandleDrag = useSegmentDrag(edgeIndex, route);

  // Every label write goes through here, so the `edgeIndex` guard is stated
  // once and the drag handlers below stay about the gesture.
  // A label is dragged where it is drawn; the file gets where it is stored.
  const shift = useCanvasShift();
  const patchEdge = useCallback(
    (updates: Partial<EdgeDef>) => {
      if (edgeIndex == null) return;
      updateEdge(edgeIndex, storedEdgePatch(shift, updates));
    },
    [edgeIndex, updateEdge, shift],
  );

  /**
   * Free-drag a label to an absolute canvas position (#845).
   *
   * A label must not BLOCK the click on its edge (#845 AC), but it also has to
   * be grabbable — so it cannot simply be `pointer-events: none`. The two
   * gestures are told apart by travel: past 3 px it is a drag and the position
   * is written; below that it is a click, and the selection is handed to the
   * edge underneath exactly as if the stroke itself had been hit.
   *
   * Every move writes through `updateEdge` under the same coalesce key, so a
   * whole drag folds into ONE undo step (ADR-0014), like a node drag.
   */
  const onLabelDrag = useCallback(
    (commit: (p: Point) => void) => (e: React.PointerEvent) => {
      // Primary button only: without this the right-click that opens the edge's
      // context menu would also start a drag and silently move the label.
      if (e.button !== 0 || edgeIndex == null) return;
      e.stopPropagation();
      e.preventDefault();
      const start = { x: e.clientX, y: e.clientY };
      let moved = false;
      const move = (ev: PointerEvent) => {
        if (Math.abs(ev.clientX - start.x) + Math.abs(ev.clientY - start.y) > 3) moved = true;
        if (moved && !locked) commit(screenToFlowPosition({ x: ev.clientX, y: ev.clientY }));
      };
      const up = () => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", up);
        if (!moved) setSelection({ kind: "edge", id: null, edgeIndex });
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
    },
    [edgeIndex, locked, screenToFlowPosition, setSelection],
  );

  // `EdgeLabelRenderer` portals its children out of the edge's SVG, but a React
  // portal still bubbles React events up the REACT tree — straight into
  // xyflow's `onEdgeContextMenu`. Swallowing it here is what keeps a right-click
  // on a label from opening the edge's "Delete edge" menu from a spot the
  // pointer never touched the stroke at.
  const onLabelContextMenu = useCallback((ev: React.MouseEvent) => {
    ev.preventDefault();
    ev.stopPropagation();
  }, []);

  // The selection ruby when this edge is the selected one, red when broken,
  // the edge grey otherwise (#177); the segment handles read the same colour.
  const isSelected = selection.kind === "edge" && selection.edgeIndex === edgeIndex;
  const missingPorts = data?.missingPorts ?? [];
  const broken = missingPorts.length > 0;
  const strokeColor = isSelected
    ? "var(--selected-edge)"
    : broken
      ? "var(--color-st-failed)"
      : "var(--cv-edge)";

  // Anchor the condition pill at the path's arc-length midpoint (#176) — the
  // median vertex drifts off-center on unbalanced routes and stacks sibling
  // pills on shared bends — nudged clear of the stroke (#845), because a pill
  // straddling a straight edge sits exactly on the midpoint segment handle and
  // eats the pointer events that handle needs. A spot that covers another
  // pill or a card moves along the wire. A dragged pill overrides all of it.
  const mid = pathMidpoint(points) ?? targetPt;
  const pinnedCondition = data?.conditionLabelPos ?? null;
  // The icon of a « limit reached » pill takes the room of two characters.
  const pillText = textOfPill(data?.label, data?.forced);
  const conditionText = data?.isLimit ? `${pillText}  ` : pillText;
  const { otherPinnedPills, twins = null, isLimit } = data ?? {};
  const spot = useMemo(() => {
    if (!conditionText) return null;
    const taken = (otherPinnedPills ?? []).map((p) => conditionPillRect(p, route.cards, p.label));
    return twins
      ? twinPillSpot(lanes, twins, route.cards, conditionText, taken)
      : conditionPillSpot(points, route.cards, conditionText, taken, isLimit ? LIMIT_PILL_ORDER : undefined);
  }, [conditionText, otherPinnedPills, points, route.cards, twins, lanes, isLimit]);
  const labelPoint: Point = pinnedCondition ?? spot?.at ?? mid;
  // Never wider than the room between the cards on its line: a long condition on a short
  // edge ellipsizes instead of covering a card's title; one dropped against a card slides.
  const pill = conditionPillPlacement(labelPoint, route.cards, conditionText);

  // On the wire, as in the design; across it from the condition pill, if any.
  const brokenAt: Point = spot ? acrossFromPill(points, spot) : mid;

  // Output labels (#845): one per carried port, near the departure, alternating
  // around the base of the arrow until the author drags them elsewhere.
  const ports = data?.ports ?? [];
  const showOutputLabels = data?.showOutputLabels === true && ports.length > 0;
  const heading = departureHeading(sourcePosition as PortSide | undefined, points);
  const outputLabelPos = data?.outputLabelPos ?? null;
  const labelSlot = data?.outputLabelSlot ?? 0;
  // Everything this edge portals into the label layer stacks with the edge
  // (#845). The layer itself is not a stacking context, so this z-index
  // competes with the node cards directly: over them for an edge drawn above,
  // level with the edge — and so painted under the later node layer — for one
  // drawn under. One notch over the edge also keeps its hit-stroke from
  // swallowing the pointer aimed at a label or handle.
  const labelZ = data?.belowNodes ? EDGE_LABELS_UNDER_NODES : EDGE_LABELS_ABOVE_NODES;

  return (
    <>
      <g
        className="cv-edge"
        data-selected={isSelected || undefined}
        data-broken={broken || undefined}
        data-limit={data?.isLimit || undefined}
        data-branch={data?.branch}
      >
        <BaseEdge
          id={id}
          path={d}
          className="cv-edge__line"
          style={{
            stroke: strokeColor,
            strokeWidth: isSelected ? 1.75 : 1.25,
            // Dashed into End and on an else branch; a broken edge too.
            strokeDasharray: broken || data?.dashed || data?.isElse ? "4 3" : undefined,
          }}
        />
        {chevron && <polyline points={chevron} className="cv-edge__chev" data-testid={`edge-chevron-${id}`} />}
      </g>
      {/* Wide invisible hit area to make click-to-select forgiving. */}
      <path
        d={pathToSvg(points)}
        fill="none"
        stroke="transparent"
        strokeWidth={14}
        style={{ pointerEvents: "stroke", cursor: "pointer" }}
        data-testid={`orthogonal-edge-hit-${id}`}
      />
      <EdgeLabelRenderer>
        {/* Output labels (#845) — one per carried port, near the departure.
            Deliberately unlike the condition pill: a small square mono tag on a
            filled `bg-3`, hairline `line` border, no coloured outline, so the
            two kinds of label are never read as the same thing. */}
        {showOutputLabels &&
          ports.map((port, i) => {
            const place = outputLabelPlacement(labelSlot + i, heading.axis, heading.dir);
            const pinned = outputLabelPos?.[port];
            const x = pinned ? pinned.x : points[0].x + place.x;
            const y = pinned ? pinned.y : points[0].y + place.y;
            // A pinned label is centred on its own position — the drag put it
            // where the cursor was, so that is the point the author aimed at.
            // An un-pinned one is anchored by its near edge and grows away from
            // the card, or a long port name vanishes under it.
            const shiftX = pinned ? "-50%" : place.align === "start" ? "0%" : "-100%";
            return (
              <div
                key={port}
                data-testid={`edge-output-label-${id}-${port}`}
                onPointerDown={onLabelDrag((p) =>
                  patchEdge({
                    output_label_pos: {
                      ...(outputLabelPos ?? {}),
                      [port]: { x: Math.round(p.x), y: Math.round(p.y) },
                    },
                  }),
                )}
                onContextMenu={onLabelContextMenu}
                className="nodrag nopan cv-port-label"
                style={{
                  position: "absolute",
                  transform: `translate(${shiftX}, -50%) translate(${x}px, ${y}px)`,
                  // `EdgeLabelRenderer` is `pointer-events: none` and children
                  // do NOT inherit an opt-in: without this the label is not
                  // merely click-through, it is invisible to the mouse — and
                  // what looks like a drag is the pane panning underneath.
                  pointerEvents: "all",
                  zIndex: labelZ,
                }}
              >
                {port}
              </div>
            );
          })}
        {broken && (
          <BrokenEdgeLabel
            edgeId={id}
            ports={missingPorts}
            at={brokenAt}
            zIndex={labelZ}
            onDelete={!locked && edgeIndex != null ? () => deleteEdge(edgeIndex) : undefined}
            onContextMenu={onLabelContextMenu}
          />
        )}
        {/* Conditional pill (ADR-0011) — always visible, draggable since #845. */}
        {data && pillText && (
          <div
            className="nodrag nopan cv-pill"
            data-testid={`edge-condition-label-${id}`}
            data-else={data.isElse || undefined}
            data-limit={data.isLimit || undefined}
            data-branch={data.branch}
            data-never-fires={data.whenNeverFires || undefined}
            data-selected={isSelected || undefined}
            title={
              data.whenNeverFires
                ? `${data.label}: never fires. Write the condition as a mapping, e.g. when: { iter: { gte: 5 } }`
                : pillText
            }
            onPointerDown={onLabelDrag((p) =>
              patchEdge({
                condition_label_pos: { x: Math.round(p.x), y: Math.round(p.y) },
              }),
            )}
            onContextMenu={onLabelContextMenu}
            style={{
              position: "absolute",
              transform: `translate(-50%, -50%) translate(${pill.x}px, ${labelPoint.y}px)`,
              maxWidth: pill.maxWidth,
              // Grabbable, not click-through (#845): a plain click still hands
              // the selection to the edge, so the pill never blocks it.
              pointerEvents: "all",
              zIndex: labelZ,
            }}
          >
            {data.isLimit && <TimerOff size={9} strokeWidth={1.75} aria-hidden />}
            {data.label}
            {data.forced && <span className="cv-pill__forced">{data.label ? " · " : ""}<b>forced</b></span>}
          </div>
        )}
        {/* Perpendicular-only segment handles, visible while the edge is
            selected (#178) — never on mere hover, and gone on deselect even
            for manual-mode edges. No `onContextMenu` action: right-click on a
            handle does NOTHING now (#844) — a waypoint goes away by being
            dragged into alignment, not by a hidden menu. */}
        {isSelected &&
          !locked &&
          handles.map((h) => (
            <div
              key={h.segmentIndex}
              className="nodrag nopan"
              data-testid={`edge-seg-handle-${id}-${h.segmentIndex}`}
              onPointerDown={onHandleDrag(h.segmentIndex, h.orientation)}
              // `EdgeLabelRenderer` portals its children out of the edge's SVG,
              // but a React portal still bubbles React events up the REACT tree —
              // straight into xyflow's `onEdgeContextMenu`. Swallowing it here is
              // what makes right-click on a handle do nothing AT ALL, rather than
              // quietly opening the edge's own menu.
              onContextMenu={(ev) => {
                ev.preventDefault();
                ev.stopPropagation();
              }}
              style={{ ...segHandleStyle(h.x, h.y, h.orientation, strokeColor), zIndex: labelZ }}
            />
          ))}
      </EdgeLabelRenderer>
    </>
  );
}
