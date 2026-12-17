/**
 * The artifact modal in the cadre de modale (CORE-418): resize, Expand, the
 * Zoom de modale of its body, remembered per kind of modal (every artifact
 * under one key, so the size and the zoom hold across iterations, files and
 * outputs). The modal takes the focus, so Ctrl+= / − / 0 reach its zoom, and
 * gives it back to its opener. The Agrandir shortcut opens its first visible
 * diagram in the Visionneuse, else toggles its Expand (CORE-544).
 */
import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { markFocusGivenBack } from "../../../shared/ui/kit/focusGivenBack";
import { useModalFrame, type ModalFrameSize } from "../../../shared/ui/kit/modalFrame";
import { diagramTarget } from "./diagramInView";

/** Controls whose arrow keys are their own (the zoom popover's steps, a field), not a page of files or iterations. */
export const ARROW_KEY_OWNERS =
  'input, textarea, select, [contenteditable="true"], [role="radio"], [role="radiogroup"], [role="slider"], [role="listbox"], [role="option"], [role="menu"], [role="menuitem"]';

export function useArtifactFrame(size: ModalFrameSize, frameKey: string) {
  const ref = useRef<HTMLDivElement>(null);
  const frame = useModalFrame(ref, { size, frameKey, preferred: () => diagramTarget(ref.current) });
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    ref.current?.focus({ preventScroll: true });
    return () => {
      markFocusGivenBack(opener);
      opener?.focus?.({ preventScroll: true });
    };
  }, []);
  return { ref, frame };
}

/** A pager arrow clicked to the first or last page (iteration, file) turns
 *  disabled under the focus, which the browser drops to <body>: the modal
 *  takes it back on each new `page`, so Ctrl+= / − / 0 keep reaching its zoom. */
export function useFocusKeptOnPaging(ref: RefObject<HTMLElement | null>, page: string) {
  useLayoutEffect(() => {
    const root = ref.current;
    const active = document.activeElement;
    if (!root) return;
    if (active == null || active === document.body || (root.contains(active) && active.matches(":disabled")))
      root.focus({ preventScroll: true });
  }, [ref, page]);
}
