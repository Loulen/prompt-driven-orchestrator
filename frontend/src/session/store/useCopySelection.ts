import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import type { Terminal } from "@xterm/xterm";
import { copyToClipboard } from "../../shared/lib/clipboard";
import { selectedText } from "../model/terminalClipboard";

/** How long « copied » / « failed » stays on the Copy button. */
const FEEDBACK_MS = 1500;

/**
 * #772: an explicit Copy button for the keyboard-less case (touch, remote
 * desktop) and as the visible hint that selection is browser-side. Uses the
 * execCommand fallback, so it works on a plain-http remote origin too. The
 * feedback's timer never outlives the terminal.
 */
export function useCopySelection(terminalRef: RefObject<Terminal | null>) {
  const [copyFeedback, setCopyFeedback] = useState<"copied" | "failed" | null>(null);
  const timer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );
  const copySelection = useCallback(async () => {
    const term = terminalRef.current;
    if (!term || !term.hasSelection()) return;
    const ok = await copyToClipboard(selectedText(term));
    setCopyFeedback(ok ? "copied" : "failed");
    if (ok) term.clearSelection();
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopyFeedback(null), FEEDBACK_MS);
  }, [terminalRef]);
  return { copyFeedback, copySelection };
}
