import { useState, type KeyboardEvent } from "react";
import { SendHorizontal } from "lucide-react";
import { Button, TextArea, usePending } from "../../../../shared/ui/kit";
import { ApiError, apiErrorMessage } from "../../../../shared/http/client";
import { replyToNode } from "../../../../session/api/sessions";
import { replyStatus, type ReplyOutcome } from "../../../model/reply";

interface ReplyBoxProps {
  runId: string;
  nodeId: string;
  /** The node's current iteration, live: the session that receives the Réponse. */
  iter: number;
  /** The agent waits for the user (a declared wait, a turn end): the box says « Answer ». */
  awaiting: boolean;
}

/** Why Send is greyed while the box is empty (ADR-0099). */
export const REPLY_EMPTY_REASON = "Write a message first";

/**
 * The Réponse (CONTEXT.md, CORE-365), at the foot of a node's session zone,
 * under both the Conversation and the Terminal: what is written here is pasted
 * and submitted into the agent's session as the user's message. Ctrl/⌘+Enter
 * sends, Enter is a line break. Open to a spectator of the terminal — it takes
 * no control. A refusal reads under the box, in the daemon's words.
 */
export default function ReplyBox({ runId, nodeId, iter, awaiting }: ReplyBoxProps) {
  const [text, setText] = useState("");
  const [outcome, setOutcome] = useState<ReplyOutcome>({ kind: "idle" });
  const { pending, run } = usePending();
  const empty = text.trim() === "";

  const send = async () => {
    if (empty || pending) return;
    try {
      const replied = await run(() => replyToNode(runId, nodeId, iter, text));
      if (!replied) return;
      setText("");
      setOutcome({ kind: "sent", pilotElsewhere: replied.pilot_elsewhere });
    } catch (cause) {
      const message =
        cause instanceof ApiError
          ? apiErrorMessage(cause.body, cause.message)
          : cause instanceof Error
            ? cause.message
            : "The reply was not sent";
      setOutcome({ kind: "refused", message });
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void send();
    }
  };

  const status = replyStatus(outcome);
  return (
    <div className="ri-reply" data-awaiting={awaiting ? "" : undefined} data-testid="reply-box">
      <div className="ri-reply__row">
        <TextArea
          className="ri-reply__input"
          rows={awaiting ? 3 : 2}
          value={text}
          placeholder={awaiting ? "Answer the agent…" : "Message the agent…"}
          aria-label="Reply to the agent"
          onChange={(e) => {
            setText(e.target.value);
            if (outcome.kind !== "idle") setOutcome({ kind: "idle" });
          }}
          onKeyDown={onKeyDown}
          data-testid="reply-input"
        />
        <Button
          icon={SendHorizontal}
          tone={awaiting && !empty ? "primary" : "default"}
          disabledReason={empty ? REPLY_EMPTY_REASON : undefined}
          pending={pending ? "Sending…" : false}
          onClick={() => void send()}
          data-testid="reply-send"
        >
          Send
        </Button>
      </div>
      <p
        className="ri-reply__status"
        data-kind={outcome.kind}
        role={outcome.kind === "refused" ? "alert" : undefined}
        data-testid="reply-status"
      >
        {status}
      </p>
    </div>
  );
}
