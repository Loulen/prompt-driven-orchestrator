import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { SendHorizontal } from "lucide-react";
import { Button, TextArea, usePending } from "../../../../shared/ui/kit";
import { ApiError, apiErrorMessage } from "../../../../shared/http/client";
import { replyToNode } from "../../../../session/api/sessions";
import { withPrefill } from "../../../model/askAbout";
import {
  PICK_EMPTY_REASON,
  pickedReply,
  replyStatus,
  sendPickedLabel,
  type ProposedAnswers,
  type ReplyOutcome,
} from "../../../model/reply";

interface ReplyBoxProps {
  runId: string;
  nodeId: string;
  /** The node's current iteration, live: the session that receives the Réponse. */
  iter: number;
  /** The agent waits for the user (a declared wait, a turn end): the box says « Answer ». */
  awaiting: boolean;
  /** The answers its wait proposes (CORE-367): chips above the box. */
  proposed?: ProposedAnswers | null;
  /**
   * Text an injected component put in the box (CORE-469): each new `id` lands
   * once, unsent, and takes the focus. Mode Chat only.
   */
  prefill?: { id: number; text: string } | null;
}

/** Why Send is greyed while the box is empty (ADR-0099). */
export const REPLY_EMPTY_REASON = "Write a message first";

/**
 * The Réponse (CONTEXT.md, CORE-365), at the foot of a node's session zone,
 * under both the Conversation and the Terminal: what is written here is pasted
 * and submitted into the agent's session as the user's message. Ctrl/⌘+Enter
 * sends, Enter is a line break. Open to a spectator of the terminal — it takes
 * no control. A refusal reads under the box, in the daemon's words.
 *
 * The answers the agent proposed with its wait (`pdo wait-user --option`,
 * CORE-367) sit above the box as chips: one click sends a choice as the
 * Réponse; with `--multi`, the chips are checked, then « Send N selected »
 * sends them joined. The box stays free for any other answer.
 */
export default function ReplyBox({ runId, nodeId, iter, awaiting, proposed, prefill }: ReplyBoxProps) {
  const [text, setText] = useState("");
  const input = useRef<HTMLTextAreaElement>(null);
  const [prefilled, setPrefilled] = useState(prefill?.id);
  if (prefill && prefilled !== prefill.id) {
    setPrefilled(prefill.id);
    setText((t) => withPrefill(t, prefill.text));
  }
  useEffect(() => {
    if (!prefill) return;
    const el = input.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [prefill?.id]); // eslint-disable-line react-hooks/exhaustive-deps -- once per new prefill
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  // A new wait (even with the same labels) starts with nothing checked.
  const [pickedFor, setPickedFor] = useState(proposed?.since);
  if (pickedFor !== proposed?.since) {
    setPickedFor(proposed?.since);
    setPicked(new Set());
  }
  const [outcome, setOutcome] = useState<ReplyOutcome>({ kind: "idle" });
  const { pending, run } = usePending();
  const empty = text.trim() === "";
  const options = proposed?.options ?? [];
  const pickedReplyText = pickedReply(options, picked);
  const pickedCount = options.filter((option) => picked.has(option)).length;

  /** Send `message`; `fromBox`: the box's own text, cleared once sent. */
  const send = async (message: string, fromBox: boolean) => {
    if (message.trim() === "" || pending) return;
    try {
      const replied = await run(() => replyToNode(runId, nodeId, iter, message));
      if (!replied) return;
      if (fromBox) setText("");
      else setPicked(new Set());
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
      void send(text, true);
    }
  };

  const toggle = (option: string) => {
    const next = new Set(picked);
    if (next.has(option)) next.delete(option);
    else next.add(option);
    setPicked(next);
    if (outcome.kind !== "idle") setOutcome({ kind: "idle" });
  };

  const status = replyStatus(outcome);
  return (
    <div className="ri-reply" data-awaiting={awaiting ? "" : undefined} data-testid="reply-box">
      {proposed && options.length > 0 && (
        <div className="ri-reply__options" role="group" aria-label="Proposed answers" data-testid="reply-options">
          {options.map((option, o) => (
            <button
              key={option}
              type="button"
              className="ri-chip"
              role={proposed.multi ? "checkbox" : undefined}
              aria-checked={proposed.multi ? picked.has(option) : undefined}
              disabled={pending}
              onClick={() => (proposed.multi ? toggle(option) : void send(option, false))}
              data-testid={`reply-option-${o}`}
            >
              <span className="ri-chip__label">{option}</span>
            </button>
          ))}
          {proposed.multi && (
            <Button
              tone={pickedCount > 0 ? "primary" : "ghost"}
              disabledReason={pickedCount === 0 ? PICK_EMPTY_REASON : undefined}
              pending={pending ? "Sending…" : false}
              onClick={() => void send(pickedReplyText, false)}
              data-testid="reply-options-send"
            >
              {sendPickedLabel(pickedCount)}
            </Button>
          )}
        </div>
      )}
      <div className="ri-reply__row">
        <TextArea
          ref={input}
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
          onClick={() => void send(text, true)}
          data-testid="reply-send"
        >
          Send
        </Button>
      </div>
      {status && (
        <p
          className="ri-reply__status"
          data-kind={outcome.kind}
          role={outcome.kind === "refused" ? "alert" : undefined}
          data-testid="reply-status"
        >
          {status}
        </p>
      )}
    </div>
  );
}
