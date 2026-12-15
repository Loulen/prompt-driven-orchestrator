import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent } from "react";
import { X, ChevronLeft, ChevronRight, Maximize, ZoomIn, ZoomOut } from "lucide-react";
import { IconButton } from "./kit";
import { MermaidFallback } from "./MermaidDiagram";
import { svgNaturalSize } from "./mermaidBlock";
import { useMermaidSvg } from "./useMermaidSvg";
import { CLICK_DISTANCE, useVisualZoom, type ContentSize } from "./useVisualZoom";
import type { Visual } from "./visual";
import { registerTransientOverlay } from "../../lib/overlays";
import { useForegroundSurface } from "../lib/useForegroundSurface";


interface Props {
  /** The series, in its order (a document's, a list's). */
  visuals: Visual[];
  /** Index into `visuals` of the visual that was opened (seeds the cursor). */
  index: number;
  onClose: () => void;
}

/** Margin around the fitted visual, in screen pixels. */
const FIT_PADDING = 48;
/** Ceiling of the zoom, × the fitted scale. */
const MAX_FACTOR = 8;

/**
 * The Visionneuse (CONTEXT.md): a visual opened large, over any modal (z-60 >
 * the modal's z-50), zoomed by the wheel toward the pointer, pinch and the
 * − / + / Fit bar, panned by a drag anywhere on the stage (`useVisualZoom`).
 * It opens fitted to the screen, never past the image's natural size, and
 * comes back fitted on every change of visual.
 *
 * Closes on Escape (stopped before a parent modal's handler), the Agrandir
 * shortcut (it is the foreground's lightbox layer, CORE-544), the ✕, or a
 * click on the backdrop made without moving (< 4 px); a click on the visual,
 * or a drag that ends over the backdrop, does not close. The focus goes back
 * to the control that opened it.
 *
 * Series-aware (#312): ‹ › and ← → move through `visuals`, clamped at both
 * ends (no wrap); « N of M » and the chevrons only for more than one visual.
 */
export default function Viewer({ visuals, index, onClose }: Props) {
  const [current, setCurrent] = useState(index);
  // Re-seed if a caller reopens at another index without unmounting
  // ("adjust state during render": no effect, no flash).
  const [seed, setSeed] = useState(index);
  if (index !== seed) {
    setSeed(index);
    setCurrent(index);
  }
  const count = visuals.length;
  const hasPrev = current > 0;
  const hasNext = current < count - 1;
  const goPrev = useCallback(() => setCurrent((c) => Math.max(0, c - 1)), []);
  const goNext = useCallback(() => setCurrent((c) => Math.min(count - 1, c + 1)), [count]);

  const { stageRef, transform: t, measured, setContentSize, zoomIn, zoomOut, fit, canZoomIn, canZoomOut, isFit, dragging } =
    useVisualZoom({ profile: "viewer", maxFactor: MAX_FACTOR, padding: FIT_PADDING });
  const visual = visuals[current] ?? visuals[0];

  // Every change of visual starts over from the fitted view, once its size is known.
  useLayoutEffect(() => {
    setContentSize(null);
  }, [current, setContentSize]);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent) => {
      // Listened in the capture phase on `window` and stopped there: a parent
      // modal's own `window` listener (Escape, ← → through iterations) never
      // sees these keys. preventDefault keeps the page from scrolling on an arrow.
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        onClose();
      } else if (e.key === "ArrowLeft") {
        e.stopImmediatePropagation();
        e.preventDefault();
        goPrev();
      } else if (e.key === "ArrowRight") {
        e.stopImmediatePropagation();
        e.preventDefault();
        goNext();
      }
    },
    [onClose, goPrev, goNext],
  );

  useEffect(() => {
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [handleKeyDown]);

  // Above every modal and terminal: the Agrandir shortcut closes it, as Escape.
  useForegroundSurface({ kind: "target", layer: "lightbox", toggle: onClose });

  // A guided tour or a followed link clears it like any transient layer (#825).
  useEffect(() => registerTransientOverlay(onClose), [onClose]);

  // The focus moves in, and back to the opener on close.
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // A pinch / Ctrl + wheel over the bar, the ✕ or a chevron must not zoom the page either.
    const el = dialog.current;
    const stopPageZoom = (e: WheelEvent) => {
      if (e.ctrlKey) e.preventDefault();
    };
    el?.addEventListener("wheel", stopPageZoom, { passive: false });
    return () => el?.removeEventListener("wheel", stopPageZoom);
  }, []);
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialog.current?.focus({ preventScroll: true });
    return () => {
      if (opener?.isConnected) opener.focus({ preventScroll: true });
    };
  }, []);

  // A focused button that turns disabled (Fit, Zoom out at the floor, a
  // chevron at an end) drops the focus out of the dialog: take it back.
  useEffect(() => {
    const active = document.activeElement;
    const disabledInside =
      active instanceof HTMLButtonElement && active.disabled && !!dialog.current?.contains(active);
    const dropped = active === document.body || disabledInside;
    if (dropped) dialog.current?.focus({ preventScroll: true });
  }, [canZoomIn, canZoomOut, isFit, hasPrev, hasNext]);

  const dismiss = useStageDismiss(onClose);
  const percent = Math.round(t.k * 100);

  return (
    <div
      ref={dialog}
      tabIndex={-1}
      className="fixed inset-0 z-[60] outline-none"
      style={{ background: "rgba(5,7,10,0.88)", backdropFilter: "blur(6px)" }}
      // A click in the viewer never reaches a parent modal's backdrop.
      onClick={(e) => e.stopPropagation()}
      role="dialog"
      aria-modal="true"
      aria-label={(visual?.kind === "image" && visual.alt) || "Visual viewer"}
      data-testid="viewer"
    >
      <div
        ref={stageRef}
        className={`pdo-unzoom absolute inset-0 touch-none overflow-hidden ${dragging ? "cursor-grabbing" : "cursor-grab"}`}
        {...dismiss}
        data-testid="viewer-stage"
      >
        <div
          className="absolute left-0 top-0 w-max"
          style={{
            transform: `translate(${t.x}px, ${t.y}px) scale(${t.k})`,
            transformOrigin: "0 0",
            // Drawn once its size is known and the view fitted to it: no flash at 100 %.
            visibility: measured ? undefined : "hidden",
          }}
          data-testid="viewer-content"
          data-zoom={t.k}
        >
          {visual && <VisualBody key={current} visual={visual} onSize={setContentSize} />}
        </div>
      </div>

      <IconButton
        icon={X}
        label="Close"
        kbd="Esc"
        onClick={onClose}
        className="absolute right-4 top-4 border border-line bg-surface-1 hover:bg-hover"
        data-testid="viewer-close"
      />
      {count > 1 && (
        <>
          <button
            type="button"
            onClick={goPrev}
            disabled={!hasPrev}
            className="absolute left-4 top-1/2 -translate-y-1/2 rounded p-1.5 text-text-3 hover:bg-hover hover:text-text disabled:opacity-30"
            aria-label="Previous visual"
            data-testid="viewer-prev"
          >
            <ChevronLeft size={28} />
          </button>
          <button
            type="button"
            onClick={goNext}
            disabled={!hasNext}
            className="absolute right-4 top-1/2 -translate-y-1/2 rounded p-1.5 text-text-3 hover:bg-hover hover:text-text disabled:opacity-30"
            aria-label="Next visual"
            data-testid="viewer-next"
          >
            <ChevronRight size={28} />
          </button>
        </>
      )}

      <div
        className="absolute bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-1 rounded-[var(--radius-ui)] border border-line bg-surface-1 px-1.5 py-1"
        role="toolbar"
        aria-label="Zoom"
        data-testid="viewer-bar"
      >
        <IconButton
          icon={ZoomOut}
          label="Zoom out"
          onClick={zoomOut}
          disabled={!canZoomOut}
          data-testid="viewer-zoom-out"
        />
        <span
          className="min-w-[3.5em] text-center font-mono text-text-2 text-[length:var(--fs-xs)]"
          aria-live="polite"
          data-testid="viewer-percent"
        >
          {percent}%
        </span>
        <IconButton
          icon={ZoomIn}
          label="Zoom in"
          onClick={zoomIn}
          disabled={!canZoomIn}
          data-testid="viewer-zoom-in"
        />
        <IconButton icon={Maximize} label="Fit" onClick={fit} disabled={isFit} data-testid="viewer-fit" />
        {count > 1 && (
          <>
            <span className="mx-1 h-4 w-px bg-line" aria-hidden />
            <span className="px-1 font-mono text-text-3 text-[length:var(--fs-xs)]" data-testid="viewer-counter">
              {current + 1} of {count}
            </span>
          </>
        )}
      </div>
    </div>
  );
}

/** One visual at its natural size; reports it once known. */
function VisualBody({ visual, onSize }: { visual: Visual; onSize: (size: ContentSize) => void }) {
  if (visual.kind === "mermaid") return <MermaidCard source={visual.source} onSize={onSize} />;
  return (
    <img
      src={visual.src}
      alt={visual.alt ?? ""}
      draggable={false}
      className="block max-w-none select-none rounded"
      style={{ boxShadow: "0 30px 80px rgba(0,0,0,0.7)" }}
      onLoad={(e) => onSize({ width: e.currentTarget.naturalWidth, height: e.currentTarget.naturalHeight })}
      onError={(e) => onSize({ width: e.currentTarget.offsetWidth || 64, height: e.currentTarget.offsetHeight || 64 })}
      data-testid="viewer-image"
    />
  );
}

/** Padding of the mermaid card, in CSS pixels. */
const CARD_PADDING = 24;
/** Border of the mermaid card (`border-line`), in CSS pixels. */
const CARD_BORDER = 1;

/**
 * A mermaid diagram redrawn from its source (`useMermaidSvg`: `strict`, the
 * current Theme and mode), as a vector at the size of its viewBox, so it stays
 * sharp at any zoom. It sits on a `surface-1` card, the background its palette
 * is computed for, legible over the dark backdrop.
 */
function MermaidCard({ source, onSize }: { source: string; onSize: (size: ContentSize) => void }) {
  const rendered = useMermaidSvg(source);
  const svg = rendered.status === "ok" ? rendered.svg : null;
  const natural = useMemo(() => (svg ? svgNaturalSize(svg) : null), [svg]);
  const fallback = useRef<HTMLDivElement>(null);
  // A passive effect: it runs after the Viewer's layout effect that forgets the
  // previous visual's size on every change of visual.
  useEffect(() => {
    if (natural) {
      const edge = 2 * (CARD_PADDING + CARD_BORDER);
      onSize({ width: natural.width + edge, height: natural.height + edge });
    } else if (rendered.status === "failed" || (svg && !natural)) {
      // Nothing to size by: the card as laid out.
      const el = fallback.current;
      onSize({ width: el?.offsetWidth || 320, height: el?.offsetHeight || 120 });
    }
  }, [natural, svg, rendered.status, onSize]);

  return (
    <div
      ref={fallback}
      className="rounded-[var(--radius-ui)] border border-line bg-surface-1"
      style={{ padding: CARD_PADDING }}
      data-testid="viewer-mermaid"
    >
      {rendered.status === "failed" ? (
        <MermaidFallback source={source} />
      ) : svg ? (
        <div
          className="mermaid-zoom__content"
          style={natural ? { width: natural.width, height: natural.height } : undefined}
          data-testid="viewer-mermaid-svg"
          // Sanitized by mermaid under `strict` (see `useMermaidSvg`).
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      ) : (
        <div aria-busy="true" />
      )}
    </div>
  );
}

/**
 * The backdrop of the Visionneuse is its stage, where a drag pans: it closes
 * only on a press and a release both on the stage itself (not on the visual)
 * less than `CLICK_DISTANCE` apart.
 */
function useStageDismiss(onDismiss: () => void) {
  const down = useRef<{ x: number; y: number } | null>(null);
  const up = useRef(false);
  return {
    onPointerDown: (e: PointerEvent) => {
      down.current = e.target === e.currentTarget ? { x: e.clientX, y: e.clientY } : null;
      up.current = false;
    },
    onPointerUp: (e: PointerEvent) => {
      const start = down.current;
      up.current =
        !!start &&
        e.target === e.currentTarget &&
        Math.hypot(e.clientX - start.x, e.clientY - start.y) < CLICK_DISTANCE;
    },
    onClick: (e: MouseEvent) => {
      const genuine = up.current && e.target === e.currentTarget;
      down.current = null;
      up.current = false;
      if (genuine) onDismiss();
    },
  };
}
