import { useLayoutEffect, useRef, type FocusEvent, type RefObject } from "react";

/**
 * Where the focus goes when the control holding it leaves the form (a line
 * replaced by another): to the first of `landings` still there. Put the handler
 * returned on the box of these controls, in the component whose render removes
 * them. Runs before the dialog sees the focus dropped, which would give it to its
 * first control; a focus already gone elsewhere stays there.
 */
export function useFocusWhenGone(...landings: RefObject<HTMLElement | null>[]) {
  /** The control of the box focused last. */
  const held = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (!held.current || held.current.isConnected) return;
    held.current = null;
    if (document.activeElement && document.activeElement !== document.body) return;
    landings.find((landing) => landing.current)?.current?.focus();
  });
  return (e: FocusEvent<HTMLElement>) => {
    // React bubbles a focus through portals: a layer opened from the box is not in it.
    if (e.currentTarget.contains(e.target)) held.current = e.target;
  };
}
