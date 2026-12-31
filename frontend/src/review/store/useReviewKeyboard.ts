import { useEffect, useRef } from "react";
import type { MutableRefObject } from "react";
import type { useReviewLayout } from "./useReviewLayout";

/** Without a key for that long, the person is no longer in the middle of a sentence. */
export const TYPING_PAUSE_MS = 1500;

/**
 * The Review page's keys (#749, #751, CORE-84): `j` / `k` file, `n` / `p` hunk,
 * `c` / `C` comment, `u` view, `[` list, `/` filter, `v` « Viewed » on the
 * current file, `←` / `→` fold the folders around the current file. Ignored while typing (Escape leaves the field) and
 * with a modifier held.
 *
 * CORE-725: `quietUntil` is set when a reload closes the box being typed in. The
 * rest of the sentence then does nothing here, until a pause or a click.
 */
export function useReviewKeyboard(
  layout: ReturnType<typeof useReviewLayout>,
  jumpComment: (dir: 1 | -1) => void,
  toggleViewedCurrent: () => void,
  quietUntil: MutableRefObject<number>,
) {
  const { view, listOpen, filter, stepFile, foldCurrent, goHunk, changeView, toggleList, filterRef } = layout;
  const viewedRef = useRef(toggleViewedCurrent);
  useEffect(() => {
    viewedRef.current = toggleViewedCurrent;
  });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) {
        if (e.key === "Escape") t.blur();
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const now = performance.now();
      if (now < quietUntil.current) {
        if (e.key.length === 1) {
          quietUntil.current = now + TYPING_PAUSE_MS;
          // The browser has its own: a space scrolls the page, `/` searches it.
          if (t === document.body) e.preventDefault();
        }
        return;
      }
      switch (e.key) {
        case "c":
          jumpComment(1);
          break;
        case "C":
          jumpComment(-1);
          break;
        case "j":
          stepFile(1);
          break;
        case "k":
          stepFile(-1);
          break;
        // Folding is the list's: not while it is hidden or filtered (the arrows then only scroll).
        case "ArrowLeft":
        case "ArrowRight":
          if (!listOpen || filter.trim()) return;
          foldCurrent(e.key === "ArrowLeft" ? "fold" : "unfold");
          break;
        case "n":
          goHunk(1);
          break;
        case "p":
          goHunk(-1);
          break;
        case "u":
          changeView(view === "split" ? "unified" : "split");
          break;
        case "[":
          toggleList();
          break;
        case "v":
          viewedRef.current();
          break;
        case "/":
          e.preventDefault();
          if (!listOpen) toggleList();
          window.setTimeout(() => filterRef.current?.focus(), 0);
          break;
        default:
          return;
      }
    };
    const onPointer = () => {
      quietUntil.current = 0;
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
    };
    // The view and list toggles are re-created every render; they read state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, listOpen, filter, stepFile, foldCurrent, goHunk, jumpComment, quietUntil]);
}
