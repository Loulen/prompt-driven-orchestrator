/** The geometry of the zoomable mermaid block of the markdown preview (`ZoomableMermaid`). */
import type { ContentSize } from "./useVisualZoom";

/** Ceiling of the block's height, in CSS pixels of the app. */
export const MAX_BLOCK_HEIGHT = 420;
/** Margin around the fitted diagram, in stage pixels. */
export const PADDING = 12;
/** Ceiling of the zoom, × the fitted scale. */
export const MAX_FACTOR = 4;
/** How long the « Pinch or Ctrl + scroll » hint stays after a plain wheel. */
export const HINT_MS = 1400;

/** The natural size of a mermaid SVG: its `viewBox`, `null` without one. */
export function svgNaturalSize(svg: string): ContentSize | null {
  const tag = svg.match(/<svg\b[^>]*>/i)?.[0] ?? "";
  const box = tag.match(/\bviewBox\s*=\s*["']([^"']+)["']/i)?.[1];
  const [, , width, height] = (box ?? "").trim().split(/[\s,]+/).map(Number);
  return width > 0 && height > 0 ? { width, height } : null;
}

/**
 * The block's height in stage pixels: the diagram's natural height at the
 * column's width (never enlarged), plus the margins, capped at `cap`.
 */
export function blockHeight(natural: ContentSize, stageWidth: number, cap: number): number {
  const room = stageWidth - 2 * PADDING;
  const scale = room > 0 ? Math.min(1, room / natural.width) : 1;
  return Math.min(cap, Math.ceil(natural.height * scale + 2 * PADDING));
}
