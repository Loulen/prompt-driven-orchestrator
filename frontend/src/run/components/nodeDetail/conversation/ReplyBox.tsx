import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { MessageSquareQuote, SendHorizontal } from "lucide-react";
import { Button, IconButton, TextArea, usePending } from "../../../../shared/ui/kit";
import { ApiError, apiErrorMessage } from "../../../../shared/http/client";
import { replyToNode } from "../../../../session/api/sessions";
import { useDraft } from "../../../store/draftStore";
import { withPrefill } from "../../../model/askAbout";
import {
  PICK_EMPTY_REASON,
  pickedReply,
  replyStatus,
  sendPickedLabel,
  sendsReply,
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
  /**
   * The Mode Chat's line (CORE-482): `leading` (the recipient) then a field
   * that grows with the text and the send icon. Enter sends, Shift+Enter is a
   * line break; a proposed answer fills the field instead of sending, under
   * « `name` proposes ».
   */
  line?: { name: string; leading?: ReactNode };
  /**
   * A Réponse leaves, before the daemon answers (the Mode Chat brings its thread back to the
   * bottom and waits for the bubble, CORE-484: the Transcript may have it before the answer).
   */
  onSend?: () => void;
  /**
   * Mode Chat: the line above the box that says the agent waits for the person
   * (CORE-488, `chat-input-needed`); the proposed answers follow it, without
   * their « proposes » label.
   */
  notice?: ReactNode;
}

/** How many lines the line's field grows to before it scrolls. */
const LINE_MAX_ROWS = 6;

/** Why Send is greyed while the box is empty (ADR-0099). */
export const REPLY_EMPTY_REASON = "Write a message first";

/** The send icon's tooltip in the Mode Chat's line: its key, then the line break's (CORE-488). */
export const LINE_SEND_HINT = "New line · Shift+Enter";

/** A refused Réponse in the Mode Chat's line: the daemon's words, and the text stays (CORE-488). */
export function notSent(message: string): string {
  return `Not sent: ${message.replace(/[.\s]+$/, "")}. Your text is kept.`;
}

/**
 * The Réponse (CONTEXT.md, CORE-365), at the foot of a node's session zone,
 * under both the Conversation and the Terminal: what is written here is typed
 * and submitted into the agent's session as the user's message (CORE-488).
 * The text in progress is the Run's **Brouillon**, kept on the device and
 * shared by every box of the Run (`useDraft`): emptied once sent, kept on a
 * refusal. In the Mode Chat's line a Réponse leaves silently — its bubble in
 * the thread says it left — and a refusal says the text is kept. Ctrl/⌘+Enter
 * sends, Enter is a line break (in the Mode Chat's `line`, Enter sends). Open to a spectator of the terminal — it takes
 * no control. A refusal reads under the box, in the daemon's words.
 *
 * The answers the agent proposed with its wait (`pdo wait-user --option`,
 * CORE-367) sit above the box as chips: one click sends a choice as the
 * Réponse; with `--multi`, the chips are checked, then « Send N selected »
 * sends them joined. The box stays free for any other answer.
 */
export default function ReplyBox({ runId, nodeId, iter, awaiting, proposed, prefill, line, onSend, notice }: ReplyBoxProps) {
  const [text, setText] = useDraft(runId);
  const input = useRef<HTMLTextAreaElement>(null);
  // Each new prefill lands once in the Brouillon (a store: never written during a render), then
  // the field takes the focus, its caret at the end of the text.
  const prefilled = useRef(prefill?.id);
  const focusAtEnd = useRef(false);
  useEffect(() => {
    if (!prefill || prefilled.current === prefill.id) return;
    prefilled.current = prefill.id;
    focusAtEnd.current = true;
    setText((t) => withPrefill(t, prefill.text));
  }, [prefill?.id]); // eslint-disable-line react-hooks/exhaustive-deps -- once per new prefill
  useLayoutEffect(() => {
    const el = input.current;
    if (!focusAtEnd.current || !el) return;
    focusAtEnd.current = false;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [text]);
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
    onSend?.();
    try {
      const replied = await run(() => replyToNode(runId, nodeId, iter, message));
      if (!replied) return;
      if (fromBox) setText("");
      else setPicked(new Set());
      // The Mode Chat's line sends silently: the bubble in the thread is the receipt.
      setOutcome(line ? { kind: "idle" } : { kind: "sent", pilotElsewhere: replied.pilot_elsewhere });
    } catch (cause) {
      const message =
        cause instanceof ApiError
          ? apiErrorMessage(cause.body, cause.message)
          : cause instanceof Error
            ? cause.message
            : "The reply was not sent";
      setOutcome({ kind: "refused", message: line ? notSent(message) : message });
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (sendsReply({ ...e, isComposing: e.nativeEvent.isComposing === true }, !!line)) {
      e.preventDefault();
      void send(text, true);
    }
  };

  // The line's field grows with its text, up to LINE_MAX_ROWS lines, then scrolls.
  const isLine = !!line;
  useLayoutEffect(() => {
    const el = input.current;
    if (!isLine || !el) return;
    el.style.height = "auto";
    const cs = getComputedStyle(el);
    const px = (v: string) => parseFloat(v) || 0;
    const border = px(cs.borderTopWidth) + px(cs.borderBottomWidth);
    const max = (px(cs.lineHeight) || 20) * LINE_MAX_ROWS + px(cs.paddingTop) + px(cs.paddingBottom) + border;
    el.style.height = `${Math.min(el.scrollHeight + border, max)}px`;
  }, [text, isLine]);

  /** A proposed answer in the line fills the field, unsent, and takes the focus. */
  const fill = (option: string) => {
    setText(option);
    if (outcome.kind !== "idle") setOutcome({ kind: "idle" });
    input.current?.focus();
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
    <div className="ri-reply" data-awaiting={awaiting ? "" : undefined} data-line={line ? "" : undefined} data-testid="reply-box">
      {notice}
      {status && line && (
        <p className="ri-reply__status" data-kind={outcome.kind} role="alert" data-testid="reply-status">
          {status}
        </p>
      )}
      {proposed && options.length > 0 && (
        <div
          className="ri-reply__options"
          role="group"
          aria-label="Proposed answers"
          data-multi={proposed.multi ? "" : undefined}
          data-testid="reply-options"
        >
          {line && !notice && (
            <span className="ri-reply__proposes">
              <MessageSquareQuote size={14} strokeWidth={1.5} aria-hidden />
              {line.name} proposes
            </span>
          )}
          {options.map((option, o) => (
            <button
              key={option}
              type="button"
              className="ri-chip"
              role={proposed.multi ? "checkbox" : undefined}
              aria-checked={proposed.multi ? picked.has(option) : undefined}
              disabled={pending}
              onClick={() => (proposed.multi ? toggle(option) : line ? fill(option) : void send(option, false))}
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
        {line?.leading}
        <TextArea
          ref={input}
          className="ri-reply__input"
          rows={line ? 1 : awaiting ? 3 : 2}
          value={text}
          placeholder={
            line ? `${awaiting ? "Answer" : "Message"} ${line.name}…` : awaiting ? "Answer the agent…" : "Message the agent…"
          }
          aria-label="Reply to the agent"
          onChange={(e) => {
            setText(e.target.value);
            if (outcome.kind !== "idle") setOutcome({ kind: "idle" });
          }}
          onKeyDown={onKeyDown}
          data-testid="reply-input"
        />
        {line ? (
          <IconButton
            icon={SendHorizontal}
            label={pending ? "Sending…" : "Send"}
            kbd="Enter"
            description={LINE_SEND_HINT}
            className="ri-reply__send"
            disabledReason={empty ? REPLY_EMPTY_REASON : pending ? "Sending…" : undefined}
            onClick={() => void send(text, true)}
            data-testid="reply-send"
          />
        ) : (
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
        )}
      </div>
      {status && !line && (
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
