import { useEffect, useRef, type KeyboardEvent as ReactKeyboardEvent, type RefObject } from "react";
import { markFocusGivenBack } from "../../shared/ui/kit/focusGivenBack";
import { keepTabInside } from "../../shared/ui/kit/focusTrap";

/** What may be drawn over the dialog and keeps its own keys: another modal, a layer of the kit, the tour. */
const ABOVE =
  '[aria-modal="true"], dialog[open], .d-pop, [data-slot="dropdown-menu-content"], .d-toasts, [data-testid="projecteur"]';

/** The keys that act on what has the focus: a ticked row, a button. */
const ACTING = new Set(["Enter", " ", "Delete", "Backspace"]);

/**
 * Whether the page must not get this key while the dialog is open. Escape goes
 * through (a tooltip, then the dialog, listen for it on `document`), and so do
 * the shortcuts held with Ctrl or Cmd.
 */
function keptFromPage(e: KeyboardEvent | ReactKeyboardEvent): boolean {
  if (e.key === "Escape") return false;
  return ACTING.has(e.key) || !(e.ctrlKey || e.metaKey);
}

/** The key that closed the dialog, still held, does nothing on the row that gets the focus. */
function ignoreHeldKey() {
  const stop = () => {
    window.removeEventListener("keydown", onDown, true);
    window.removeEventListener("keyup", stop, true);
  };
  const onDown = (e: KeyboardEvent) => {
    if (!e.repeat) return stop();
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  window.addEventListener("keydown", onDown, true);
  window.addEventListener("keyup", stop, true);
}

/**
 * Gives the focus back: to the opener while it is on the page, else to the
 * list. A row often leaves after the dialog does (the list is read again): until
 * the user moves the focus, one dropped to the page goes to the list.
 */
function giveFocusBack(opener: HTMLElement | null, pane: Element | null) {
  const land = () => {
    const list = pane?.querySelector<HTMLElement>(".lp-scroll");
    for (const el of [opener, list]) {
      if (!el?.isConnected || el === document.body) continue;
      markFocusGivenBack(el);
      el.focus({ preventScroll: true });
      if (document.activeElement === el) return;
    }
  };
  land();
  ignoreHeldKey();
  if (!pane) return;
  const left = new MutationObserver(() => {
    if (document.activeElement === null || document.activeElement === document.body) land();
  });
  const stop = () => {
    left.disconnect();
    document.removeEventListener("focusin", moved, true);
    document.removeEventListener("pointerdown", stop, true);
  };
  const moved = (e: FocusEvent) => {
    if (e.target !== opener) stop();
  };
  left.observe(pane, { childList: true, subtree: true });
  document.addEventListener("focusin", moved, true);
  document.addEventListener("pointerdown", stop, true);
}

/**
 * The focus of the bulk dialog (CORE-772). It enters as the dialog opens, on
 * the control marked `data-autofocus` (the one that destroys nothing), else on
 * the box; a phase that takes the focused button away puts it there again. Tab
 * stays inside, no key but Escape reaches the page behind, and the focus goes
 * back to the opener or to its list. An Escape pressed with the focus left in
 * the list is the dialog's too (`close`): there it would clear the selection.
 * Mounting is opening.
 *
 * Returns the `onKeyDown` of the dialog's backdrop.
 */
export function useBulkDialogFocus(boxRef: RefObject<HTMLElement | null>, phase: string, close: () => void) {
  const focusSafe = useRef(() => {
    const box = boxRef.current;
    (box?.querySelector<HTMLElement>("[data-autofocus]") ?? box)?.focus({ preventScroll: true });
  });

  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const box = boxRef.current;
    // Drawn out of the list it is about (over the whole app): the left panel's.
    const pane = box?.closest(".lp-pane") ?? document.querySelector("aside .lp-pane");
    focusSafe.current();
    return () => {
      // In a modal opened over the dialog (the command palette): it stays there.
      const at = document.activeElement;
      if (box?.contains(at) || !at?.closest(ABOVE)) giveFocusBack(opener, pane);
    };
  }, [boxRef]);

  useEffect(() => {
    const at = document.activeElement;
    const box = boxRef.current;
    // On a control that is still there (the zoom, the close), or in a layer above: left alone.
    if (at !== box && (box?.contains(at) || at?.closest(ABOVE))) return;
    focusSafe.current();
  }, [boxRef, phase]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const box = boxRef.current;
      if (!box) return;
      const inside = e.target instanceof Node && box.contains(e.target);
      if (!inside && e.target instanceof Element && e.target.closest(ABOVE)) return;
      if (e.key === "Tab") {
        if (keepTabInside(e, box)) e.stopImmediatePropagation();
        return;
      }
      if (e.key === "Escape" && !inside && e.target !== document.body) {
        e.preventDefault();
        e.stopImmediatePropagation();
        close();
        return;
      }
      // Inside, a key held since the opening does not press Cancel or Close.
      if (inside ? !(e.repeat && ACTING.has(e.key)) : !keptFromPage(e)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (!inside) focusSafe.current();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [boxRef, close]);

  return (e: ReactKeyboardEvent) => {
    if (keptFromPage(e)) e.stopPropagation();
  };
}
