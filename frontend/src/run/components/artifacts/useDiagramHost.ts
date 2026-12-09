import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { TargetSurface } from "../../../shared/lib/foreground";
import { firstVisible, type DiagramHost, type HostedDiagram } from "../../../shared/ui/diagramHost";

/** Document order: the diagram higher in the markdown first. */
function byDocumentOrder(a: HostedDiagram, b: HostedDiagram) {
  return a.el.compareDocumentPosition(b.el) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1;
}

/**
 * CORE-427: the artefact modal as the host of its diagrams. It knows the
 * first visible one (the highest that crosses the scrolling body), which the
 * Agrandir shortcut opens before enlarging the modal (`preferred`), and the
 * diagram open large, if any.
 *
 * `bodyRef` goes on the scrolling zone. `refresh` reads the first visible
 * again, for a change of layout the hook does not see (the modal enlarged or
 * collapsed).
 */
export function useDiagramHost() {
  const body = useRef<HTMLDivElement>(null);
  const diagrams = useRef<HostedDiagram[]>([]);
  const observer = useRef<ResizeObserver | null>(null);
  const [target, setTarget] = useState<HostedDiagram | null>(null);
  const [opened, setOpened] = useState<HostedDiagram | null>(null);

  const findFirstVisible = useCallback((): HostedDiagram | null => {
    const zone = body.current;
    if (!zone) return null;
    const shown = diagrams.current.filter((d) => d.el.isConnected).sort(byDocumentOrder);
    return firstVisible(shown, (d) => d.el.getBoundingClientRect(), zone.getBoundingClientRect());
  }, []);

  const refresh = useCallback(() => setTarget(findFirstVisible()), [findFirstVisible]);

  const register = useCallback(
    (diagram: HostedDiagram) => {
      diagrams.current.push(diagram);
      observer.current?.observe(diagram.el);
      // The diagram open large drawn again (a change of theme): show the new drawing.
      setOpened((open) => (open?.el === diagram.el ? diagram : open));
      refresh();
      return () => {
        diagrams.current = diagrams.current.filter((d) => d !== diagram);
        observer.current?.unobserve(diagram.el);
        refresh();
      };
    },
    [refresh],
  );

  // The first visible changes as the body scrolls, as the window or a diagram
  // changes size (a diagram renders), as an image loads and moves what is
  // under it (`load` does not bubble: caught in the capture phase).
  useEffect(() => {
    const zone = body.current;
    if (!zone) return;
    zone.addEventListener("scroll", refresh, { passive: true });
    zone.addEventListener("load", refresh, true);
    window.addEventListener("resize", refresh);
    if (typeof ResizeObserver !== "undefined") {
      const ro = new ResizeObserver(() => refresh());
      ro.observe(zone);
      for (const d of diagrams.current) ro.observe(d.el);
      observer.current = ro;
    }
    return () => {
      zone.removeEventListener("scroll", refresh);
      zone.removeEventListener("load", refresh, true);
      window.removeEventListener("resize", refresh);
      observer.current?.disconnect();
      observer.current = null;
    };
  }, [refresh]);

  const host = useMemo<DiagramHost>(() => ({ register, target, open: setOpened }), [register, target]);

  /** The surface the shortcut aims at before the modal: the first visible diagram, read at the keystroke. */
  const preferred = useCallback((): TargetSurface | null => {
    const diagram = findFirstVisible();
    return diagram && { kind: "target", layer: "lightbox", toggle: () => setOpened(diagram) };
  }, [findFirstVisible]);

  const close = useCallback(() => setOpened(null), []);

  return { host, bodyRef: body, preferred, opened, close, refresh, diagramOnScreen: target !== null };
}
