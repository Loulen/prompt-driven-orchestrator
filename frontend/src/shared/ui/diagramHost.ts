import { createContext, useContext } from "react";

/**
 * CORE-427: the diagrams (rendered mermaid) of a view that can open them large.
 * The view (the artefact modal) provides a host; each rendered diagram
 * registers in it, learns whether it is the one the Agrandir shortcut aims at
 * (the first visible), and asks the host to open it large. Without a host a
 * diagram renders as before, with no Expand button.
 */

/** A rendered diagram, as it registers in its host. */
export interface HostedDiagram {
  /** Its frame in the page: where it is, for « the first visible ». */
  el: HTMLElement;
  /** The SVG markup mermaid produced, and the id it carries. */
  svg: string;
  svgId: string;
}

export interface DiagramHost {
  /** Register a rendered diagram; the returned function unregisters it. */
  register: (diagram: HostedDiagram) => () => void;
  /** The diagram the shortcut aims at now (the first visible), if any. */
  target: HostedDiagram | null;
  /** Open this diagram large. */
  open: (diagram: HostedDiagram) => void;
}

export const DiagramHostContext = createContext<DiagramHost | null>(null);

export function useDiagramHostContext(): DiagramHost | null {
  return useContext(DiagramHostContext);
}

/** The vertical span of a box, in viewport coordinates (`getBoundingClientRect`). */
export interface Span {
  top: number;
  bottom: number;
}

/**
 * « The first visible diagram »: the highest of the boxes that cross the view
 * (a sliver counts, a box only touching its edge does not). `null` when none
 * crosses it. Boxes of the same height keep their order (the document's).
 */
export function firstVisible<T>(items: readonly T[], spanOf: (item: T) => Span, view: Span): T | null {
  let best: { item: T; top: number } | null = null;
  for (const item of items) {
    const { top, bottom } = spanOf(item);
    if (bottom <= top) continue; // not laid out (hidden, detached)
    if (top >= view.bottom || bottom <= view.top) continue;
    if (best === null || top < best.top) best = { item, top };
  }
  return best?.item ?? null;
}

/**
 * The SVG under another id: the diagram stays in the page under the overlay,
 * and mermaid scopes its styles and markers by the SVG's id (`#id .node`,
 * `url(#id_arrow)`), which must not resolve to the copy left behind.
 */
export function withOwnId(svg: string, svgId: string, suffix: string): string {
  if (!svgId) return svg;
  const escaped = svgId.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return svg.replace(new RegExp(`${escaped}(?![A-Za-z0-9])`, "g"), `${svgId}-${suffix}`);
}
