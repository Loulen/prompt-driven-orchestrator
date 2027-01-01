import { Hourglass, Server } from "lucide-react";
import { followWaitLink } from "../../../run/model/waitLink";
import type { WaitReason } from "../../../shared/generated/WaitReason";
import { Banner, Button } from "../../../shared/ui/kit";
import { useHostedSession } from "../../store/useHostedSession";

/** What to do, in the tooltip and for a screen reader: an Enter alone does
 *  not answer the agent. */
export const WAITING_HINT = "Type your answer in the terminal, then press Enter";

/**
 * « Waiting for you » while the agent of a Session hébergée waits for a
 * person (`pdo wait-user`), with what it asked (CORE-125); « Waiting for a
 * place » while nothing runs it yet, with the reason. Nothing otherwise. Set
 * aside, it has no terminal to answer in: the question alone.
 */
export default function SessionWaiting({ session: id }: { session: string }) {
  const { session } = useHostedSession(id);
  if (session?.state === "starting" && session.waiting) return <WaitingForAPlace why={session.waiting} />;
  if (session?.state !== "awaiting_user") return null;
  const question = session.wait_message?.trim() || "its agent waits for an answer";
  const hint = session.set_aside ? null : WAITING_HINT;
  return (
    <div data-testid="hosted-session-waiting" title={hint ? `${question} · ${hint}` : question}>
      <Banner tone="awaiting" title="Waiting for you" text={question} />
      {hint && <span className="sr-only">{hint}</span>}
    </div>
  );
}

/** Neutral: nobody has to act, it starts by itself. */
function WaitingForAPlace({ why }: { why: WaitReason }) {
  const { link } = why;
  return (
    <div data-testid="hosted-session-waiting-place">
      <Banner
        tone="skipped"
        icon={Hourglass}
        wrap
        title="Waiting for a place"
        text={[why.reason, why.remedy].filter(Boolean).join(" ")}
        actions={
          link && (
            <Button size="sm" icon={Server} onClick={() => followWaitLink(link)}>
              {why.link_label || "Open"}
            </Button>
          )
        }
      />
    </div>
  );
}
