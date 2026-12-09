/**
 * An Escape a layer opened over the dialog owns: a popover or a menu (the
 * Zoom de modale's popover, a Select) closes itself first. A dialog that
 * listens for Escape on `window` or in the capture phase runs before the
 * layer's own listener, so it asks this before closing.
 */
export function escapeForALayer(e: KeyboardEvent): boolean {
  if (e.defaultPrevented) return true;
  if (e.target instanceof Element && e.target.closest('.d-pop, [data-slot="dropdown-menu-content"]')) return true;
  return document.querySelector(".d-pop") !== null;
}
