/**
 * The series of a markdown document (CONTEXT.md): its Visuels, images and
 * mermaid diagrams, in the order of the document. Each visual of the rendered
 * preview registers itself under its position in the source (the offset of its
 * node), so two identical images or diagrams stay two entries, and a mermaid
 * that fails to render leaves it (nothing to open large).
 */
import { useCallback, useMemo, useRef } from "react";
import type { Visual } from "./visual";

export interface VisualSeries {
  /** Registers the visual found at offset `at` of the document; returns its removal. */
  register: (at: number, visual: Visual) => () => void;
  /** Opens the series on the visual registered at `at`. */
  open: (at: number) => void;
  /** Opens `visual` on its own: a visual with no known position in the document. */
  openAlone: (visual: Visual) => void;
}

/** The series of `entries` in the document's order, and the index of the one at `at` (-1 if absent). */
export function seriesAt(entries: ReadonlyMap<number, Visual>, at: number): { visuals: Visual[]; index: number } {
  const offsets = [...entries.keys()].sort((a, b) => a - b);
  return { visuals: offsets.map((o) => entries.get(o) as Visual), index: offsets.indexOf(at) };
}

/**
 * The series of the document shown. Registering writes a ref, never a state:
 * a poll-driven re-render of the preview does not re-render its owner (#369).
 * `onOpen` receives the series and the index of the visual opened.
 */
export function useVisualSeries(onOpen: (visuals: Visual[], index: number) => void): VisualSeries {
  const entries = useRef(new Map<number, Visual>());
  const register = useCallback((at: number, visual: Visual) => {
    entries.current.set(at, visual);
    return () => {
      if (entries.current.get(at) === visual) entries.current.delete(at);
    };
  }, []);
  const open = useCallback(
    (at: number) => {
      const { visuals, index } = seriesAt(entries.current, at);
      if (index >= 0) onOpen(visuals, index);
    },
    [onOpen],
  );
  const openAlone = useCallback((visual: Visual) => onOpen([visual], 0), [onOpen]);
  return useMemo(() => ({ register, open, openAlone }), [register, open, openAlone]);
}
