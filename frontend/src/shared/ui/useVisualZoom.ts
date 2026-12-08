/**
 * The zoom of a Visuel (CONTEXT.md): one `XYPanZoom` of `@xyflow/system`
 * (the engine of the canvas, d3-zoom underneath) on a stage element, its
 * transform handed back to be applied to the content. Shared by the
 * Visionneuse and the zoomable mermaid block of the markdown preview.
 *
 * Two gesture profiles:
 * - `viewer`: the wheel zooms toward the pointer, pinch zooms, a drag pans.
 * - `inline`: the wheel alone is left to the page (it scrolls the document),
 *   Ctrl + wheel and pinch zoom, a mouse drag pans; a one-finger swipe is
 *   left to the page too (it scrolls), two fingers pinch.
 * In both, a pinch / Ctrl + wheel never reaches the browser's page zoom, and a
 * double-click does not zoom.
 *
 * The floor is the fitted view (the visual is never smaller than when it
 * opened), the ceiling `maxFactor` × the fitted scale. The stage must be drawn
 * at a zoom of 1 against the screen (`.pdo-unzoom` under the UI scale): d3
 * reads the pointer in screen pixels, and the transform is written in the
 * stage's pixels.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { XYPanZoom, PanOnScrollMode, type PanZoomInstance } from "@xyflow/system";

export type ZoomProfile = "viewer" | "inline";

export interface VisualZoomOptions {
  profile: ZoomProfile;
  /** Ceiling, as a multiple of the fitted scale. */
  maxFactor: number;
  /** Margin kept around the fitted content, in stage pixels. */
  padding?: number;
  /** Largest fitted scale: 1 never blows a visual past its natural size. */
  maxFitScale?: number;
}

export interface ZoomTransform {
  x: number;
  y: number;
  k: number;
}

export interface ContentSize {
  width: number;
  height: number;
}

export interface VisualZoom {
  /** Callback ref of the stage: the element that takes the gestures. */
  stageRef: (el: HTMLElement | null) => void;
  /** The transform to apply to the content (`transform-origin: 0 0`). */
  transform: ZoomTransform;
  /** The content's size is known, and the view fitted to it. */
  measured: boolean;
  /** The content's natural size, `null` until it is known. */
  setContentSize: (size: ContentSize | null) => void;
  zoomIn: () => void;
  zoomOut: () => void;
  fit: () => void;
  canZoomIn: boolean;
  /** False at the floor: the fitted view. */
  canZoomOut: boolean;
  /** The view is the fitted one. */
  isFit: boolean;
  /** A drag is panning the content. */
  dragging: boolean;
}

/** A step of the + / − buttons, the canvas' own. */
const STEP = 1.2;
const EPS = 1e-3;
/** A press that moves farther than this is a drag, not a click (`useStageDismiss`). */
export const CLICK_DISTANCE = 4;

const INFINITE_EXTENT: [[number, number], [number, number]] = [
  [Number.NEGATIVE_INFINITY, Number.NEGATIVE_INFINITY],
  [Number.POSITIVE_INFINITY, Number.POSITIVE_INFINITY],
];

/** The fitted transform of `content` centred in a `stage`-sized box. */
export function fitTransform(
  stage: ContentSize,
  content: ContentSize | null,
  padding: number,
  maxFitScale: number,
): ZoomTransform {
  if (!content || content.width <= 0 || content.height <= 0 || stage.width <= 0 || stage.height <= 0) {
    return { x: 0, y: 0, k: 1 };
  }
  const room = (n: number) => Math.max(1, n - 2 * padding);
  const k = Math.min(room(stage.width) / content.width, room(stage.height) / content.height, maxFitScale);
  return { x: (stage.width - content.width * k) / 2, y: (stage.height - content.height * k) / 2, k };
}

export function useVisualZoom({ profile, maxFactor, padding = 0, maxFitScale = 1 }: VisualZoomOptions): VisualZoom {
  const [stage, setStage] = useState<HTMLElement | null>(null);
  const [content, setContent] = useState<ContentSize | null>(null);
  const [transform, setTransform] = useState<ZoomTransform>({ x: 0, y: 0, k: 1 });
  const [fitted, setFitted] = useState<ZoomTransform>({ x: 0, y: 0, k: 1 });
  // The content the view was last fitted to: drawn only once fitted, never a frame at 100 %.
  const [fittedFor, setFittedFor] = useState<ContentSize | null>(null);
  const [dragging, setDragging] = useState(false);
  const panZoom = useRef<PanZoomInstance | null>(null);

  useEffect(() => {
    if (!stage) return;
    // d3 ends a wheel gesture on a 150 ms timer that `destroy` does not clear:
    // once torn down, its late callbacks must not set the state of a gone hook.
    let alive = true;
    const setDraggingAlive = (d: boolean) => {
      if (alive) setDragging(d);
    };
    const instance = XYPanZoom({
      domNode: stage,
      minZoom: EPS,
      maxZoom: 1 / EPS,
      translateExtent: INFINITE_EXTENT,
      viewport: { x: 0, y: 0, zoom: 1 },
      onDraggingChange: setDraggingAlive,
    });
    instance.update({
      noWheelClassName: "nowheel",
      noPanClassName: "nopan",
      preventScrolling: profile === "viewer",
      panOnScroll: false,
      panOnDrag: true,
      panOnScrollMode: PanOnScrollMode.Free,
      panOnScrollSpeed: 0.5,
      userSelectionActive: false,
      zoomOnPinch: true,
      zoomOnScroll: profile === "viewer",
      zoomOnDoubleClick: false,
      zoomActivationKeyPressed: false,
      lib: "pdo",
      onTransformChange: ([x, y, k]) => {
        if (alive) setTransform({ x, y, k });
      },
      connectionInProgress: false,
      paneClickDistance: CLICK_DISTANCE,
    });
    panZoom.current = instance;
    // Safari's own pinch (`gesture*`) zooms the page: its wheel + ctrlKey twin drives d3.
    const stopGesture = (e: Event) => e.preventDefault();
    stage.addEventListener("gesturestart", stopGesture);
    stage.addEventListener("gesturechange", stopGesture);
    // Inline, a one-finger swipe scrolls the page: kept from d3 (whose touchmove
    // cancels the scroll) in the capture phase, which runs before its listener.
    const leaveSwipe = (e: TouchEvent) => {
      if (e.touches.length < 2) e.stopImmediatePropagation();
    };
    if (profile === "inline") stage.addEventListener("touchmove", leaveSwipe, { capture: true });
    return () => {
      alive = false;
      stage.removeEventListener("touchmove", leaveSwipe, { capture: true });
      stage.removeEventListener("gesturestart", stopGesture);
      stage.removeEventListener("gesturechange", stopGesture);
      instance.destroy();
      panZoom.current = null;
    };
  }, [stage, profile]);

  const applyFit = useCallback(() => {
    const instance = panZoom.current;
    if (!instance || !stage) return;
    const next = fitTransform({ width: stage.clientWidth, height: stage.clientHeight }, content, padding, maxFitScale);
    setFitted(next);
    setFittedFor(content);
    instance.setScaleExtent([next.k, next.k * maxFactor]);
    void instance.setViewport({ x: next.x, y: next.y, zoom: next.k });
  }, [stage, content, padding, maxFitScale, maxFactor]);

  // Fitted when the content (a new visual) or the stage arrives.
  useEffect(() => {
    applyFit();
  }, [applyFit]);

  // A resized stage moves the floor; a fitted view stays fitted.
  const latest = useRef({ applyFit, transform, fitted });
  useEffect(() => {
    latest.current = { applyFit, transform, fitted };
  });
  useEffect(() => {
    if (!stage || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      const { applyFit: refit, transform: t, fitted: f } = latest.current;
      const next = fitTransform({ width: stage.clientWidth, height: stage.clientHeight }, content, padding, maxFitScale);
      // Fitted, or now below the new floor: fitted again.
      if (sameTransform(t, f) || t.k < next.k - EPS) refit();
      else {
        setFitted(next);
        panZoom.current?.setScaleExtent([next.k, next.k * maxFactor]);
      }
    });
    ro.observe(stage);
    return () => ro.disconnect();
  }, [stage, content, padding, maxFitScale, maxFactor]);

  // The same size again (a re-measure, a re-render) keeps the person's zoom: only a new size refits.
  const setContentSize = useCallback(
    (size: ContentSize | null) =>
      setContent((prev) =>
        prev && size && prev.width === size.width && prev.height === size.height ? prev : size,
      ),
    [],
  );

  const zoomIn = useCallback(() => void panZoom.current?.scaleBy(STEP), []);
  const zoomOut = useCallback(() => void panZoom.current?.scaleBy(1 / STEP), []);

  return useMemo(
    () => ({
      stageRef: setStage,
      transform,
      measured: content !== null && fittedFor === content,
      setContentSize,
      zoomIn,
      zoomOut,
      fit: applyFit,
      canZoomIn: transform.k < fitted.k * maxFactor - EPS,
      canZoomOut: transform.k > fitted.k + EPS,
      isFit: sameTransform(transform, fitted),
      dragging,
    }),
    [transform, content, fittedFor, setContentSize, zoomIn, zoomOut, applyFit, fitted, maxFactor, dragging],
  );
}

function sameTransform(a: ZoomTransform, b: ZoomTransform): boolean {
  return Math.abs(a.k - b.k) < EPS && Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5;
}
