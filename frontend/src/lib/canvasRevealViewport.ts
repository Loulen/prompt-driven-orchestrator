/**
 * Where the canvas goes when a guided tour asks it to show some cards (#825,
 * CORE-609): pure, so it can be tested without a DOM.
 *
 * A step can light several cards (« Connect tester to End »). Revealing only the
 * first left the second under the inspector, so the union of the boxes is framed
 * together. Panning only happens when part of that union is cut off; the zoom
 * drops only when the union cannot fit at the current zoom, and never rises
 * (the #825 « never magnify » rule).
 */

import type { FlowRect, Viewport } from "./paneResizeViewport";

export interface FramePadding {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

/** Half a pixel of rounding is not a cut. */
const EPSILON = 0.5;

/** The smallest box holding every given box, or `null` for none. */
export function unionRect(boxes: readonly FlowRect[]): FlowRect | null {
  if (boxes.length === 0) return null;
  const left = Math.min(...boxes.map((b) => b.x));
  const top = Math.min(...boxes.map((b) => b.y));
  const right = Math.max(...boxes.map((b) => b.x + b.width));
  const bottom = Math.max(...boxes.map((b) => b.y + b.height));
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/**
 * The viewport that puts `box` (flow coordinates) in a `frame` (screen pixels),
 * or `null` when it is already entirely in it. The box is centred in the room
 * the padding leaves (more at the top, for the floating toolbar), so a box
 * dezoomed to fit just does not slide under it.
 */
export function revealViewport(
  viewport: Viewport,
  frame: { width: number; height: number },
  box: FlowRect,
  padding: FramePadding,
  minZoom: number,
): Viewport | null {
  const { zoom } = viewport;
  const left = box.x * zoom + viewport.x;
  const top = box.y * zoom + viewport.y;
  const right = left + box.width * zoom;
  const bottom = top + box.height * zoom;
  const inFrame =
    left >= -EPSILON && top >= -EPSILON && right <= frame.width + EPSILON && bottom <= frame.height + EPSILON;
  if (inFrame) return null;

  const roomX = frame.width - padding.left - padding.right;
  const roomY = frame.height - padding.top - padding.bottom;
  const fits = Math.min(
    box.width > 0 ? roomX / box.width : Infinity,
    box.height > 0 ? roomY / box.height : Infinity,
  );
  const nextZoom = Math.max(minZoom, Math.min(zoom, fits));
  return {
    x: padding.left + roomX / 2 - (box.x + box.width / 2) * nextZoom,
    y: padding.top + roomY / 2 - (box.y + box.height / 2) * nextZoom,
    zoom: nextZoom,
  };
}
