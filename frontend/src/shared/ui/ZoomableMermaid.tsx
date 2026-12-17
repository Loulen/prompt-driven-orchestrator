import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Expand, Maximize, ZoomIn, ZoomOut } from "lucide-react";
import { IconButton, Kbd } from "./kit";
import { MermaidFallback } from "./MermaidDiagram";
import { useMermaidSvg } from "./useMermaidSvg";
import { HINT_MS, MAX_BLOCK_HEIGHT, MAX_FACTOR, PADDING, blockHeight, svgNaturalSize } from "./mermaidBlock";
import { useVisualZoom, type ContentSize } from "./useVisualZoom";
import { appZoom } from "./zoom";

/**
 * The diagram's place in its document's series (`useVisualSeries`): `register`
 * enrols it (returns its removal), `open` opens the Visionneuse on it.
 */
export interface SeriesSlot {
  register: () => () => void;
  open: () => void;
}

/**
 * A ```mermaid fence of the markdown preview, zoomable in place (CONTEXT.md:
 * a Visuel). The render is `MermaidDiagram`'s, `useMermaidSvg` (`strict`, live Theme); an
 * invalid diagram keeps the raw-code fallback, with no frame and no bar, and
 * never joins the series. With a `series`, the bar ends on Expand, which opens
 * the Visionneuse on the diagram.
 */
export default function ZoomableMermaid({ source, series }: { source: string; series?: SeriesSlot }) {
  const rendered = useMermaidSvg(source);
  // In the series from the start, so the order holds while it renders; out of it once it fails.
  const failed = rendered.status === "failed";
  useLayoutEffect(() => (failed ? undefined : series?.register()), [series, failed]);
  if (rendered.status === "failed") return <MermaidFallback source={source} />;
  if (rendered.status === "pending") return <div className="mermaid-block" aria-busy="true" />;
  const natural = svgNaturalSize(rendered.svg);
  // Mermaid always sizes its SVG by a viewBox; without one, the plain diagram.
  if (!natural) return <div className="mermaid-block" data-testid="mermaid-diagram" dangerouslySetInnerHTML={{ __html: rendered.svg }} />;
  return <ZoomFrame svg={rendered.svg} natural={natural} series={series} />;
}

/**
 * The frame: a stage of capped height where the `inline` profile of
 * `useVisualZoom` takes the gestures (Ctrl + wheel and pinch zoom toward the
 * pointer, a drag pans, the wheel alone scrolls the document), and the
 * [Fit][Zoom in][Zoom out] bar, shown on hover and on focus-within. A plain
 * wheel shows, for a moment, how to zoom.
 *
 * The stage is drawn at a zoom of 1 against the screen (`.pdo-unzoom`), as the
 * Visionneuse's: the pointer and the transform share screen pixels at any UI
 * scale.
 */
function ZoomFrame({ svg, natural, series }: { svg: string; natural: ContentSize; series?: SeriesSlot }) {
  const { stageRef, transform: t, measured, setContentSize, zoomIn, zoomOut, fit, canZoomIn, canZoomOut, isFit, dragging } =
    useVisualZoom({ profile: "inline", maxFactor: MAX_FACTOR, padding: PADDING });

  // The same size again is ignored by the hook: only a new one (a re-render in another palette) refits.
  useEffect(() => setContentSize(natural), [natural, setContentSize]);

  // The stage's width (the column's, in screen pixels) and the cap at the UI scale.
  const [stage, setStage] = useState<HTMLElement | null>(null);
  const [box, setBox] = useState({ width: 0, cap: MAX_BLOCK_HEIGHT });
  useLayoutEffect(() => {
    if (!stage) return;
    const read = () => {
      const next = { width: stage.clientWidth, cap: MAX_BLOCK_HEIGHT * appZoom(stage.parentElement) };
      setBox((prev) => (prev.width === next.width && prev.cap === next.cap ? prev : next));
    };
    read();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(read);
    ro.observe(stage);
    return () => ro.disconnect();
  }, [stage]);
  const attachStage = useCallback(
    (el: HTMLElement | null) => {
      stageRef(el);
      setStage(el);
    },
    [stageRef],
  );
  const height = blockHeight(natural, box.width, box.cap);

  // A plain wheel scrolls the page and shows the hint; a Ctrl + wheel / pinch
  // over the bar or the hint must not zoom the page either (the stage's own is
  // stopped by the engine).
  const frame = useRef<HTMLDivElement>(null);
  const [hint, setHint] = useState(false);
  useEffect(() => {
    const el = frame.current;
    if (!el) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) {
        e.preventDefault();
        setHint(false);
        return;
      }
      setHint(true);
      clearTimeout(timer);
      timer = setTimeout(() => setHint(false), HINT_MS);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      clearTimeout(timer);
      el.removeEventListener("wheel", onWheel);
    };
  }, []);

  return (
    <div ref={frame} className="mermaid-zoom group relative" data-testid="mermaid-zoom">
      <div
        ref={attachStage}
        className={`pdo-unzoom relative select-none overflow-hidden ${dragging ? "cursor-grabbing" : "cursor-grab"}`}
        // A one-finger swipe scrolls the page (`useVisualZoom`'s inline profile); the page never pinch-zooms here.
        style={{ height, touchAction: "pan-x pan-y" }}
        data-testid="mermaid-zoom-stage"
      >
        <div
            className="mermaid-zoom__content absolute left-0 top-0"
          style={{
            width: natural.width,
            height: natural.height,
            transform: `translate(${t.x}px, ${t.y}px) scale(${t.k})`,
            transformOrigin: "0 0",
            // Drawn once its size is known and the view fitted to it: no flash at 100 %.
            visibility: measured ? undefined : "hidden",
          }}
          data-testid="mermaid-diagram"
          data-zoom={t.k}
          // Sanitized by mermaid under `strict` (see `useMermaidSvg`).
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      </div>

      <div
        className="mermaid-zoom__bar absolute right-2 top-2 flex items-center gap-0.5 rounded-[var(--radius-ui)] border border-line bg-surface-1 p-0.5 opacity-0 transition-opacity duration-[120ms] group-focus-within:opacity-100 group-hover:opacity-100"
        role="toolbar"
        aria-label="Diagram zoom"
        data-testid="mermaid-zoom-bar"
      >
        {/* Greyed, not disabled: a greyed button keeps the focus (and the bar shown) and stays on the Tab path. */}
        <IconButton
          icon={Maximize}
          label="Fit"
          size="sm"
          onClick={fit}
          disabledReason={isFit ? "The whole diagram is shown." : undefined}
          data-testid="mermaid-fit"
        />
        <IconButton
          icon={ZoomIn}
          label="Zoom in"
          size="sm"
          onClick={zoomIn}
          disabledReason={canZoomIn ? undefined : "Largest zoom reached."}
          data-testid="mermaid-zoom-in"
        />
        <IconButton
          icon={ZoomOut}
          label="Zoom out"
          size="sm"
          onClick={zoomOut}
          disabledReason={canZoomOut ? undefined : "The whole diagram is shown."}
          data-testid="mermaid-zoom-out"
        />
        {series && (
          <>
            <span className="mx-0.5 h-4 w-px bg-line" aria-hidden />
            <IconButton
              icon={Expand}
              label="Expand"
              description="Open in the viewer"
              size="sm"
              onClick={series.open}
              data-viewer-expand=""
              data-testid="mermaid-expand"
            />
          </>
        )}
      </div>

      {/* Always mounted: a live region announces the text it receives. */}
      <div
        className={`mermaid-zoom__hint pointer-events-none absolute inset-0 flex items-center justify-center transition-opacity duration-[120ms] ${hint ? "opacity-100" : "opacity-0"}`}
        role="status"
        data-testid="mermaid-zoom-hint"
        data-shown={hint || undefined}
      >
        {hint && (
          <span className="rounded-[var(--radius-ui)] border border-line bg-surface-1 px-3 py-1.5 text-text-2 text-[length:var(--fs-sm)]">
            Pinch or <Kbd>Ctrl</Kbd> + scroll to zoom
          </span>
        )}
      </div>
    </div>
  );
}
