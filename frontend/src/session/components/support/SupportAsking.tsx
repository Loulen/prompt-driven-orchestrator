import { useEffect, useState } from "react";
import { Banner, Button } from "../../../shared/ui/kit";
import { useSupportAgent, type Asking } from "../../store/supportAgentStore";

/** A question read sooner than this shows nowhere but in the terminal. */
export const SHOW_WAITING_AFTER_MS = 1_000;

/**
 * Under the terminal of the Agent de support: the question that waits for it to
 * read, once that lasts, or the one that was not sent, with why, to ask again
 * once the terminal above is ready.
 */
export default function SupportAsking({ asking }: { asking: Asking }) {
  const ask = useSupportAgent((s) => s.ask);
  const dismiss = useSupportAgent((s) => s.dismissAsking);
  const [lasts, setLasts] = useState(false);
  const { id, question, refusal } = asking;
  useEffect(() => {
    const timer = setTimeout(() => setLasts(true), SHOW_WAITING_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);
  if (refusal === null && !lasts) return null;
  return (
    <div className="sa-asking" data-mode="dark" data-testid="support-agent-asking" data-phase={refusal ? "refused" : "waiting"}>
      {refusal === null ? (
        <Banner tone="running" title="Waiting for the agent to read" text={question} />
      ) : (
        <Banner
          tone="failed"
          wrap
          title="Your question was not sent"
          text={refusal.charAt(0).toUpperCase() + refusal.slice(1)}
          detail={question}
          actions={
            <>
              <Button size="sm" onClick={() => {
                  dismiss(id);
                  void ask(question);
                }} data-testid="support-asking-again">
                Ask again
              </Button>
              <Button size="sm" tone="ghost" onClick={() => dismiss(id)} data-testid="support-asking-dismiss">
                Dismiss
              </Button>
            </>
          }
        />
      )}
    </div>
  );
}
