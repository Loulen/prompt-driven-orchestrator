import { useEffect, useState } from "react";
import { LoaderCircle, Square } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";
import type { CurrentAction } from "../../model/chatWork";
import { formatDuration } from "../../model/runDuration";

/**
 * « The agent is working » (design W1, CORE-462), under the last event of the
 * thread: a spinner, what the agent does now (« Bash · ls »; « is working… »
 * between two calls), the time since its turn began, and Interrupt, which only
 * exists while it works. The refusal of an Interrupt reads under the line.
 */
export default function WorkingBar({
  name,
  action,
  since,
  pending,
  refusal,
  onInterrupt,
}: {
  /** The node's name. */
  name: string;
  action: CurrentAction | null;
  /** When the turn began, if known: the chrono shows from it. */
  since: string | null;
  /** An Interrupt is on its way. */
  pending: boolean;
  /** Why the last Interrupt did not go, if it did not. */
  refusal: string | null;
  onInterrupt: () => void;
}) {
  const elapsed = useElapsed(since);
  return (
    <div className="chat-working" data-testid="chat-working">
      <div className="chat-working__line">
        <LoaderCircle size={14} strokeWidth={1.75} className="d-spin chat-working__spin" aria-hidden />
        <span className="chat-working__what" data-testid="chat-working-what">
          {action ? (
            <>
              <b>{action.name}</b>
              {action.summary && <code title={action.summary}>{action.summary}</code>}
            </>
          ) : (
            `${name} is working…`
          )}
        </span>
        {elapsed && (
          <span className="chat-working__time" data-testid="chat-working-time">
            {elapsed}
          </span>
        )}
        <IconButton
          icon={Square}
          size="sm"
          label="Interrupt"
          disabled={pending}
          onClick={onInterrupt}
          data-testid="chat-interrupt"
        />
      </div>
      {refusal && (
        <p className="chat-working__refusal" role="alert" data-testid="chat-interrupt-refusal">
          {refusal}
        </p>
      )}
    </div>
  );
}

/** The time since `since`, ticking every second; `null` while it is unknown. */
function useElapsed(since: string | null): string | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!since) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [since]);
  if (!since) return null;
  const start = Date.parse(since);
  return Number.isNaN(start) ? null : formatDuration(Math.max(0, now - start));
}
