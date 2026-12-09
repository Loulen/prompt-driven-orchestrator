/**
 * The Tab trap of a dialog drawn without a native modal `<dialog>` (the
 * OverlayDialog, a modal made by hand): the focus never walks out of it to the
 * page underneath.
 */
import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { FOCUSABLE } from "./layer";

/**
 * Keeps a Tab inside `box`: past its last control back to the first, before its
 * first back to the last, and a focus left on the page (the opener, the body)
 * comes into it. A Tab between two of its controls stays the browser's.
 * Returns whether it moved the focus (and cancelled the key).
 */
export function keepTabInside(e: KeyboardEvent | ReactKeyboardEvent, box: HTMLElement): boolean {
  if (e.key !== "Tab") return false;
  const active = document.activeElement;
  const shown = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (el) => el.offsetParent !== null || el === active,
  );
  const first = shown[0];
  const last = shown[shown.length - 1];
  const inside = active instanceof Node && box.contains(active);
  let target: HTMLElement | undefined;
  if (!first || !last) target = inside ? undefined : box;
  else if (!inside) target = e.shiftKey ? last : first;
  else if (e.shiftKey && (active === first || active === box)) target = last;
  else if (!e.shiftKey && active === last) target = first;
  if (!target) return false;
  e.preventDefault();
  target.focus({ preventScroll: true });
  return true;
}
