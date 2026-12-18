/**
 * Bring cards into frame when a guided tour asks for it (#825, CORE-609).
 */

import type { ReactFlowInstance } from "@xyflow/react";
import { useEffect } from "react";
import { CARD_HEIGHT, CARD_WIDTH } from "../../lib/nodePlacement";
import { registerCanvasReveal } from "../../lib/canvasReveal";
import { revealViewport, unionRect } from "../../lib/canvasRevealViewport";
import type { FlowRect } from "../../lib/paneResizeViewport";
import { uiZoom } from "../../lib/uiScale";
import { CANVAS_FIT_PADDING, CANVAS_MIN_ZOOM } from "./usePaneToggleReframe";

/** `CANVAS_FIT_PADDING` in pixels: room for the floating toolbar at the top. */
const REVEAL_PADDING = {
  top: parseFloat(CANVAS_FIT_PADDING.top),
  right: parseFloat(CANVAS_FIT_PADDING.right),
  bottom: parseFloat(CANVAS_FIT_PADDING.bottom),
  left: parseFloat(CANVAS_FIT_PADDING.left),
};

export function useCanvasReveal(reactFlowRef: React.RefObject<HTMLDivElement | null>, reactFlow: ReactFlowInstance) {
  // #825 (FP iteration 2): the canvas's answer to `scrollIntoView`. A card is
  // inside a transformed viewport, so scrolling the page never reaches it — a
  // guided tour pointing at a node the reader has panned away from would light a
  // rectangle off screen and wait forever. Panning only ever happens when a
  // card is NOT already in frame: whoever asks is describing a wish, and a canvas
  // that re-centred on every ask would be yanking itself around under the mouse.
  // CORE-609: a step's cards are framed together (their union), so the second
  // one of « Connect tester to End » is not left under the inspector.
  useEffect(
    () =>
      registerCanvasReveal((nodeIds) => {
        const wrapper = reactFlowRef.current;
        if (!wrapper) return;
        const rect = wrapper.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return;
        const boxes: FlowRect[] = [];
        for (const id of nodeIds) {
          const node = reactFlow.getInternalNode(id);
          if (!node) continue;
          const { x, y } = node.internals.positionAbsolute;
          boxes.push({ x, y, width: node.measured.width ?? CARD_WIDTH, height: node.measured.height ?? CARD_HEIGHT });
        }
        const box = unionRect(boxes);
        if (!box) return;
        const next = revealViewport(
          reactFlow.getViewport(),
          { width: rect.width, height: rect.height },
          box,
          REVEAL_PADDING,
          CANVAS_MIN_ZOOM * uiZoom(),
        );
        if (next) void reactFlow.setViewport(next, { duration: 250 });
      }),
    [reactFlow, reactFlowRef],
  );
}
