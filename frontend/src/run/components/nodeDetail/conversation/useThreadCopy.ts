import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { copyToClipboard } from "../../../../shared/lib/clipboard";

/** How long « copied » / « failed » stays on the Copy button (the terminal's). */
const FEEDBACK_MS = 1500;

/** The page's selection when it lies inside `root`, or `""`. */
function selectionWithin(root: HTMLElement | null): string {
  const selection = document.getSelection();
  if (!root || !selection || selection.isCollapsed || selection.rangeCount === 0) return "";
  const range = selection.getRangeAt(0);
  if (!root.contains(range.commonAncestorContainer)) return "";
  return selection.toString();
}

/**
 * CORE-354: the Copy of the Conversation — the text selected in the thread, as
 * the terminal's Copy takes its own selection. Follows the page's selection, so
 * the button is on only while something of the thread is selected.
 */
export function useThreadCopy(rootRef: RefObject<HTMLElement | null>) {
  const [hasSelection, setHasSelection] = useState(false);
  const [copyFeedback, setCopyFeedback] = useState<"copied" | "failed" | null>(null);
  const timer = useRef<number | null>(null);
  useEffect(() => {
    const onChange = () => setHasSelection(selectionWithin(rootRef.current) !== "");
    document.addEventListener("selectionchange", onChange);
    return () => document.removeEventListener("selectionchange", onChange);
  }, [rootRef]);
  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );
  const copy = useCallback(async () => {
    const text = selectionWithin(rootRef.current);
    if (text === "") return;
    const ok = await copyToClipboard(text);
    setCopyFeedback(ok ? "copied" : "failed");
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopyFeedback(null), FEEDBACK_MS);
  }, [rootRef]);
  return { hasSelection, copyFeedback, copy: () => void copy() };
}
