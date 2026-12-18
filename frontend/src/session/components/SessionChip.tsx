import { useCallback, useEffect, useRef, useState } from "react";
import { Terminal } from "lucide-react";
import { IconButton } from "../../shared/ui/kit";
import { copyToClipboard } from "../../shared/lib/clipboard";
import { sessionChipLabel, sessionCopyNotice, type SessionCopyFeedback } from "../model/terminalIdentity";

/** How long the chip says what its copy did, before it names the session again. */
const FEEDBACK_MS = 1500;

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
        <span className="ri-term-bar__copy-notice" data-testid="term-session-notice" data-feedback={feedback} role="status">
          {notice}
        </span>
      )}
    </span>
  );
}
