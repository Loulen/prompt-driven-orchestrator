import { useState, type FormEvent } from "react";
import { Moon, SendHorizontal } from "lucide-react";
import { ResumeSetAsideButton } from "../../../run/components/nodeDetail/SetAsideBanner";
import { refusedOutcome, replyStatus, sentOutcome, type ReplyOutcome } from "../../../run/model/reply";
import { setAsideListLine } from "../../../run/model/setAside";
import { useDraft } from "../../../run/store/draftStore";
import type { SetAside } from "../../../shared/generated/SetAside";
import { ApiError, apiErrorMessage } from "../../../shared/http/client";
import { Button, TextInput, usePending } from "../../../shared/ui/kit";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";
import { replyToNode } from "../../api/sessions";
import { SESSION_ITER, SESSION_NODE } from "../../model/sessionRun";

/** Why Answer is greyed while the field is empty (ADR-0099). */
export const ANSWER_EMPTY_REASON = "Write an answer first";

/**
 * Under the last screen of a session set aside: where its place went, the
 * answer that resumes it (kept until it is back) and Resume, without one.
 */
export default function SessionSetAsideFooter({ runId, setAside }: { runId: string; setAside: SetAside }) {
  const [text, setText] = useDraft(runId);
  const [outcome, setOutcome] = useState<ReplyOutcome>({ kind: "idle" });
  const { pending, run } = usePending();
  const empty = text.trim() === "";
  const answer = async (e: FormEvent) => {
    e.preventDefault();
    if (empty || pending) return;
    try {
      const replied = await run(() => replyToNode(runId, SESSION_NODE, SESSION_ITER, text));
      if (!replied) return;
      setText("");
      setOutcome(sentOutcome(replied));
    } catch (cause) {
      const said = cause instanceof Error ? cause.message : "The answer was not sent";
      setOutcome(
        cause instanceof ApiError
          ? refusedOutcome(cause.body, apiErrorMessage(cause.body, said))
          : refusedOutcome(undefined, said),
      );
    }
  };
  const status = replyStatus(outcome) || (setAside.refusal ? `Resume refused: ${setAside.refusal}` : "");
  const resumable = setAside.phase === "set_aside";
  return (
    <form className="sr-foot" onSubmit={(e) => void answer(e)} data-testid="session-set-aside-foot" data-phase={setAside.phase}>
      <div className="sr-foot__line">
        <Moon size={13} strokeWidth={1.5} aria-hidden />
        <span className="sr-foot__text">
          {resumable ? (
            <>
              Set aside <RelativeDate at={setAside.since} form="long" fallback={setAside.since} />: its place went to others.
            </>
          ) : (
            setAsideListLine(setAside)
          )}
        </span>
        <TextInput
          small
          className="sr-foot__field"
          aria-label="Answer to resume it"
          placeholder="Answer to resume it"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            if (outcome.kind !== "idle") setOutcome({ kind: "idle" });
          }}
          data-testid="session-answer"
        />
        <Button
          size="sm"
          tone="primary"
          type="submit"
          icon={SendHorizontal}
          pending={pending && "Sending…"}
          disabledReason={empty ? ANSWER_EMPTY_REASON : undefined}
          data-testid="session-answer-send"
        >
          Answer
        </Button>
        {resumable && <ResumeSetAsideButton runId={runId} testId="session-resume" />}
      </div>
      {status && (
        <p className="sr-foot__status" role="alert" data-kind={outcome.kind} data-testid="session-answer-status">
          {status}
        </p>
      )}
    </form>
  );
}
