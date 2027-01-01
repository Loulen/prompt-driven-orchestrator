/**
 * The toasts above the footer of the open window (CONTEXT.md, *Messages au-dessus
 * du pied*): while a window with a footer is open, the stack sits 8 px above the
 * highest one, so that it never covers a button. The frame every window wears
 * (`useModalFrame`) registers it here; the stack measures the footers, which move
 * with the window's size, its content and the UI scale. A native `<dialog>` does not
 * count: the browser draws it over the toasts, which would go up behind its box.
 */
import { useLayoutEffect, useSyncExternalStore, type RefObject } from "react";
import { useUiScale } from "../../lib/uiScale";
import { useIsBehind } from "../lib/behindLayer";
import { useToasts } from "./toast";
import { appZoom } from "./zoom";

/** The footers: the kit's frame, the artifact modal. */
const FOOT = ".d-frame__foot, .art__foot";
/** What gives way when a footer appears or grows in a window that keeps its size. */
const BODY = ".d-frame__body, .art__body";
/** Between the stack and the footer, in CSS px. */
const GAP = 8;
/** Read by `.d-toasts` (kit.css), which never goes below its resting place. */
const CLEAR = "--toasts-clear";

let windows: readonly HTMLElement[] = [];
const listeners = new Set<() => void>();

function setWindows(next: readonly HTMLElement[]): void {
  windows = next;
  for (const notify of listeners) notify();
}

function subscribe(notify: () => void): () => void {
  listeners.add(notify);
  return () => listeners.delete(notify);
}

/** The window `ref` points at keeps the toasts above its footer while it is mounted and in front. */
export function useWindowUnderToasts(ref: RefObject<HTMLElement | null>): void {
  const behind = useIsBehind();
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root || behind || root instanceof HTMLDialogElement) return;
    setWindows([...windows, root]);
    return () => setWindows(windows.filter((w) => w !== root));
  }, [ref, behind]);
}

/** The bottom of the stack in CSS px, from the tops of the footers and the window's height in screen px; 0 without a footer. */
export function clearance(footTops: readonly number[], viewportHeight: number, zoom: number): number {
  return footTops.length === 0 ? 0 : (viewportHeight - Math.min(...footTops)) / zoom + GAP;
}

/** The tops of the footers drawn in `root`, a window inside it included, a native dialog left out. */
function footTops(root: HTMLElement): number[] {
  return [...root.querySelectorAll(FOOT)]
    .filter((foot) => !foot.closest("dialog"))
    .map((foot) => foot.getBoundingClientRect())
    .filter((rect) => rect.height > 0)
    .map((rect) => rect.top);
}

/** Keep the toast stack `stackRef` points at above the footers of the open windows. */
export function useToastClearance(stackRef: RefObject<HTMLElement | null>): void {
  const open = useSyncExternalStore(subscribe, () => windows);
  const toasts = useToasts((s) => s.toasts);
  const scale = useUiScale();
  useLayoutEffect(() => {
    const stack = stackRef.current;
    if (!stack || toasts.length === 0 || open.length === 0) return;
    const place = () => {
      const px = clearance(open.flatMap(footTops), window.innerHeight, appZoom(stack));
      if (px > 0) stack.style.setProperty(CLEAR, `${px}px`);
      else stack.style.removeProperty(CLEAR);
    };
    place();
    window.addEventListener("resize", place);
    const watch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(place);
    for (const root of open) {
      watch?.observe(root);
      const body = root.querySelector(BODY);
      if (body) watch?.observe(body);
    }
    return () => {
      window.removeEventListener("resize", place);
      watch?.disconnect();
      stack.style.removeProperty(CLEAR);
    };
  }, [stackRef, open, toasts, scale]);
}
