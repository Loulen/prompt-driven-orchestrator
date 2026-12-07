import { useCallback, useEffect, useRef } from "react";
import { isAtBottom } from "./usePinToBottom";

/** The room kept above a line `reveal` brings into view, in px. */
const REVEAL_MARGIN = 8;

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
 * shrinking under them is not them scrolling away. The hook lives as long as
 * its thread (the thread is keyed by node and iteration).
 */
export function useFollowBottom(
  scrollRef: React.RefObject<HTMLElement | null>,
  contentRef: React.RefObject<HTMLElement | null>,
  /** Called on each resize of the pane or its content, after the hook followed it. */
  onResize?: () => void,
) {
  const followingRef = useRef(true);

  const toBottom = useCallback(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [scrollRef]);

  const handleScroll = useCallback(() => {
    const el = scrollRef.current;
    if (el) followingRef.current = isAtBottom(el);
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

  const reveal = useCallback(
    (target: HTMLElement) => {
      const el = scrollRef.current;
      if (!el) return;
      const top = target.getBoundingClientRect().top - el.getBoundingClientRect().top + el.scrollTop - REVEAL_MARGIN;
      el.scrollTop = Math.max(0, Math.min(el.scrollHeight - el.clientHeight, top));
      followingRef.current = isAtBottom(el);
    },
    [scrollRef],
  );

  return { followingRef, handleScroll, follow, reveal };
}
