import { useState, type FormEvent } from "react";
import { Moon, Play, SendHorizontal } from "lucide-react";
import type { SupportAsideView } from "../../../shared/generated/SupportAsideView";
import { Button, TextInput } from "../../../shared/ui/kit";
import { asideLine } from "../../model/supportAgent";
import { isAsking, useSupportAgent } from "../../store/supportAgentStore";
import "../run/sessionRun.css";

/** Why Ask is greyed while the field is empty (ADR-0099). */
export const QUESTION_EMPTY_REASON = "Write a question first";

/**
 * Under the last screen of the Agent de support set aside: why it stopped, the
 * question that resumes it (kept when it did not) and Resume, without one.
 */
export default function SupportAsideFooter({ setAside, runner }: { setAside: SupportAsideView | null; runner: string | null }) {
  const ask = useSupportAgent((s) => s.ask);
  const resume = useSupportAgent((s) => s.resume);
  const pending = useSupportAgent((s) => s.pending || isAsking(s));
  // The question that was not sent says why, under this foot.
  const said = useSupportAgent((s) => s.asking.some((a) => a.refusal !== null));
  const [question, setQuestion] = useState("");
  const aside = setAside ?? { idle_secs: null, resuming: false, refusal: null };
  const empty = question.trim() === "";
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (empty || pending) return;
    if (await ask(question.trim())) setQuestion("");
  };
  return (
    <form
      className="sr-foot sa-foot"
      onSubmit={(e) => void submit(e)}
      data-testid="support-set-aside-foot"
      data-phase={aside.resuming ? "resuming" : "set_aside"}
    >
      <div className="sr-foot__line">
        <Moon size={13} strokeWidth={1.5} aria-hidden />
        <span className="sr-foot__text" role="status">
          {asideLine(aside, runner)}
        </span>
        {!aside.resuming && (
          <>
            <TextInput
              small
              className="sr-foot__field"
              aria-label="Ask a question to resume it"
              placeholder="Ask a question to resume it"
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              data-testid="support-aside-question"
            />
            <Button
              size="sm"
              tone="primary"
              type="submit"
              icon={SendHorizontal}
              disabled={pending}
              disabledReason={empty ? QUESTION_EMPTY_REASON : undefined}
              data-testid="support-aside-ask"
            >
              Ask
            </Button>
            <Button
              size="sm"
              icon={Play}
              disabled={pending}
              title="Resumes it without a question, to type in its terminal"
              onClick={() => void resume()}
              data-testid="support-aside-resume"
            >
              Resume
            </Button>
          </>
        )}
      </div>
      {aside.refusal && !aside.resuming && !said && (
        <p className="sr-foot__status" role="alert" data-kind="refused" data-testid="support-aside-refusal">
          Resume refused: {aside.refusal}
        </p>
      )}
    </form>
  );
}
