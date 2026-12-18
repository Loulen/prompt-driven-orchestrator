import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Terminal } from "lucide-react";
import { IconButton } from "../../shared/ui/kit";
import { copyToClipboard } from "../../shared/lib/clipboard";
import { sessionChipLabel, sessionCopyNotice, type SessionCopyFeedback } from "../model/terminalIdentity";

/** How long the chip says what its copy did, before it names the session again. */
const FEEDBACK_MS = 1500;
/** The gap the notice keeps from the bar's edges, in px. */
const BAR_INSET = 4;

/**
 * How far left the notice moves to stay inside its bar: none when it fits beside
 * the chip, else just its overflow, never past the bar's left edge.
 */
function noticeShift(notice: DOMRect, bar: DOMRect): number {
  const overflow = notice.right - (bar.right - BAR_INSET);
  if (overflow <= 0) return 0;
  return -Math.max(0, Math.min(overflow, notice.left - (bar.left + BAR_INSET)));
}

/**
 * The tmux session name once it is no longer the terminal's title (« Identité
 * du terminal »): its tooltip gives the full name, a click copies it for a
 * `tmux attach -t`, through the same clipboard path as every Copy (#772).
 */
export default function SessionChip({ session }: { session: string }) {
  const [feedback, setFeedback] = useState<SessionCopyFeedback>(null);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const copy = useCallback(async () => {
    const ok = await copyToClipboard(session);
    setFeedback(ok ? "copied" : "failed");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setFeedback(null), FEEDBACK_MS);
  }, [session]);
  const notice = sessionCopyNotice(feedback);
  const noticeRef = useRef<HTMLSpanElement>(null);
  // A long identity pushes the chip to the bar's right end: anchored beside it, the
  // notice would run past the edge and the panel would clip it.
  useLayoutEffect(() => {
    const el = noticeRef.current;
    const bar = el?.closest(".ri-term-bar");
    if (!el || !bar) return;
    el.style.setProperty("--copy-notice-shift", "0px");
    const shift = noticeShift(el.getBoundingClientRect(), bar.getBoundingClientRect());
    el.style.setProperty("--copy-notice-shift", `${shift}px`);
  }, [notice]);
  return (
    <span className="ri-term-bar__chip">
      <IconButton
        icon={Terminal}
        size="sm"
        label={sessionChipLabel(session, feedback)}
        data-testid="term-session-chip"
        data-session={session}
        data-feedback={feedback ?? undefined}
        onClick={() => void copy()}
      />
      {/* The tooltip closes on the click: the bar says what the copy did, over
          the bar rather than in its flow, so the identity never shrinks. */}
      {notice && (
        <span ref={noticeRef} className="ri-term-bar__copy-notice" data-testid="term-session-notice" data-feedback={feedback} role="status">
          {notice}
        </span>
      )}
    </span>
  );
}
