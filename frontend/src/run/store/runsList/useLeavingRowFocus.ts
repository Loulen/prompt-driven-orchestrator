import { useLayoutEffect, useRef, type RefObject } from "react";
import { archivingOf } from "./archivingRuns";

/** Whether nothing holds the focus, or only the list itself. */
function unheld(list: Element): boolean {
  const at = document.activeElement;
  return at === null || at === document.body || at === list;
}

/**
 * The focus when the row of an archived Run leaves the list (CORE-773): held
 * by the row, or by nothing, it goes to the next row after a gesture made with
 * the keyboard, to the list after one made with the mouse. A focus the person
 * moved elsewhere meanwhile stays where it is.
 *
 * Returns the ref of the row.
 */
export function useLeavingRowFocus(runId: string): RefObject<HTMLDivElement | null> {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const row = ref.current;
    // Runs as the row unmounts, still in the document.
    return () => {
      const gesture = archivingOf(runId);
      const list = row?.closest<HTMLElement>(".lp-scroll");
      if (!row || !gesture || !list) return;
      if (!row.contains(document.activeElement) && !unheld(list)) return;
      const rows = [...list.querySelectorAll<HTMLElement>("[data-run-row]")];
      const at = rows.indexOf(row);
      // The nearest after it, else the nearest before; those leaving with it are gone by then.
      const next = [...rows.slice(at + 1), ...rows.slice(0, at).reverse()];
      queueMicrotask(() => {
        if (!list.isConnected || !unheld(list)) return;
        const target = gesture.byKeyboard ? next.find((el) => el.isConnected) : undefined;
        (target ?? list).focus({ preventScroll: true });
      });
    };
  }, [runId]);
  return ref;
}
