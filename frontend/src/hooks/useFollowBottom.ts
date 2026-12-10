import { useCallback, useEffect, useRef } from "react";
import { toCss } from "../shared/ui/zoom";
import { isAtBottom } from "./usePinToBottom";

/** The room kept above a line `reveal` brings into view, in CSS px. */
const REVEAL_MARGIN = 8;
/** How far under the hook's own scroll its event may read, snapped to device pixels, in px. */
const SNAP = 1;

/**
 * Where `target` starts in what `el` scrolls, in CSS px from its top. A rect is
 * in screen pixels and `scrollTop` in CSS pixels: under the app's zoom
 * (`--app-zoom`) the two differ, by more the further the line is (CORE-489).
 */
function contentOffset(el: HTMLElement, target: HTMLElement): number {
  return toCss(target.getBoundingClientRect().top - el.getBoundingClientRect().top, el) + el.scrollTop;
}

/**
 * Keeps a thread at its bottom while its reader is there (CORE-484): what
 * arrives, a component that grows once drawn, a pane that shrinks (a phone's
 * keyboard opening) all leave the reader on the latest line. A reader who
 * scrolled up stays where they are. `follow` brings the reader back down and
 * keeps them there (after sending a Réponse); `reveal` brings a line into
 * view, at the bottom if it fits there, else at the top (the person's own
 * bubble, with what follows it under).
 *
 * Unlike `usePinToEnd`, a resize does not drop a reader at the bottom: the pane
 * shrinking under them is not them scrolling away. Nor does the event of a
 * scroll the hook made: it lands a frame later, maybe after a component grew,
 * so it measures the pane short of a bottom the reader never left. Only a
 * scroll above the place the hook put them is the reader's. `scrollTo` places
 * the reader the same way; `offsetOf` tells where a line starts in the thread
 * (`contentOffset`). The hook lives as long as its thread (the Mode
 * Conversation's is keyed by node and iteration, the Mode Chat's by Run).
 */
export function useFollowBottom(
  scrollRef: React.RefObject<HTMLElement | null>,
  contentRef: React.RefObject<HTMLElement | null>,
  /** Called on each resize of the pane or its content, after the hook followed it. */
  onResize?: () => void,
) {
  const followingRef = useRef(true);
  // Where the hook's own last scroll left the reader, as the pane clamped it; null once they scrolled.
  const placedRef = useRef<number | null>(null);

  const scrollTo = useCallback(
    (top: number) => {
      const el = scrollRef.current;
      if (!el) return;
      el.scrollTop = top;
      placedRef.current = el.scrollTop;
    },
    [scrollRef],
  );

  const toBottom = useCallback(() => {
    const el = scrollRef.current;
    if (el) scrollTo(el.scrollHeight);
  }, [scrollRef, scrollTo]);

  const handleScroll = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;
    if (isAtBottom(el)) followingRef.current = true;
    else if (placedRef.current === null || el.scrollTop < placedRef.current - SNAP) {
      followingRef.current = false;
      placedRef.current = null;
    }
  }, [scrollRef]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (followingRef.current) toBottom();
      onResize?.();
    });
    observer.observe(el);
    if (contentRef.current) observer.observe(contentRef.current);
    return () => observer.disconnect();
  }, [scrollRef, contentRef, toBottom, onResize]);

  const follow = useCallback(() => {
    followingRef.current = true;
    toBottom();
  }, [toBottom]);

  const offsetOf = useCallback(
    (target: HTMLElement) => {
      const el = scrollRef.current;
      return el ? contentOffset(el, target) : 0;
    },
    [scrollRef],
  );

  const reveal = useCallback(
    (target: HTMLElement) => {
      const el = scrollRef.current;
      if (!el) return;
      const top = offsetOf(target) - REVEAL_MARGIN;
      scrollTo(Math.max(0, Math.min(el.scrollHeight - el.clientHeight, top)));
      followingRef.current = isAtBottom(el);
    },
    [scrollRef, scrollTo, offsetOf],
  );

  return { followingRef, handleScroll, follow, reveal, scrollTo, offsetOf };
}
