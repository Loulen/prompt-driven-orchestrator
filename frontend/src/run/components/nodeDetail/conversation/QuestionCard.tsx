import { useEffect, useState } from "react";
import Markdown from "react-markdown";
import { Check, SquareTerminal } from "lucide-react";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../../shared/markdown/plugins";
import { Button, TextInput, usePending } from "../../../../shared/ui/kit";
import type { NativeQuestionItem } from "../../../../shared/generated/NativeQuestionItem";
import type { NodeState } from "../../../../shared/generated/NodeState";
import { answerNativeQuestion } from "../../../../session/api/sessions";
import type { QuestionEntry } from "../../../model/conversation";
import {
  answeredPreview,
  clickOption,
  nativeAnswers,
  NO_PICK,
  questionCardState,
  shownPreview,
  takesOwnAnswer,
  typeOther,
  type QuestionPick,
} from "../../../model/nativeQuestion";

interface QuestionCardProps {
  runId: string;
  nodeId: string;
  /** The iteration on screen, and whether it still runs. */
  iter: number;
  live: boolean;
  /** The node, to tell whether PDO's hook holds the wait (absent: a preview). */
  node?: Pick<NodeState, "status" | "iter" | "awaiting" | "set_aside">;
  tool: QuestionEntry;
  /** « Open the terminal »: this panel only. */
  onOpenTerminal?: () => void;
}

const INCOMPLETE = "Answer every question, then submit.";

/** Under the question of a node set aside: its session is stopped, the Réponse box answers. */
export const SET_ASIDE_HINT = "Answer in the reply box below: the answer resumes the Run";

/** How long a sent answer may wait for the Transcript before the card points at the terminal. */
export const SENT_GRACE_MS = 20_000;

/**
 * A native question in the thread (CONTEXT.md « Question native », CORE-366):
 * one card for the dialog, each question with its options as chips (one, or
 * several for a multiple choice) and « Other » for one's own answer. « Submit
 * answers » has PDO type the keys of the dialog into the session; the card
 * then reads the answers off the Transcript. A question no wait of PDO holds
 * is answered in the terminal; one in a session set aside with its Run
 * (ADR-0133), in the Réponse box, which resumes it. An option's preview
 * (the table the dialog shows beside it, CORE-542) is shown under its question.
 */
export default function QuestionCard({ runId, nodeId, iter, live, node, tool, onOpenTerminal }: QuestionCardProps) {
  const { questions, answers } = tool.question;
  const state = questionCardState({ status: tool.status, answered: !!answers }, node, iter, live);

  if (state === "open") {
    return (
      <OpenCard
        runId={runId}
        nodeId={nodeId}
        iter={iter}
        index={tool.index}
        questions={questions}
        onOpenTerminal={onOpenTerminal}
      />
    );
  }
  return (
    <div className="ri-cv__card ri-qc" data-state={state} data-testid="question-card">
      {questions.map((question, q) => (
        <div key={q} className="ri-qc__q">
          <QuestionLine question={question} />
          <OptionPreview
            q={q}
            text={state === "answered" ? answeredPreview(question, answers?.[q]) : shownPreview(question)}
          />
          {state === "answered" ? (
            <div className="ri-qc__answer" data-testid={`question-answer-${q}`}>
              <Check size={14} strokeWidth={1.75} aria-hidden />
              <span>{answers?.[q] || "—"}</span>
            </div>
          ) : (
            <div className="ri-qc__options">{question.options.map((o) => o.label).join(" · ")}</div>
          )}
        </div>
      ))}
      {state === "terminal" && (
        <div className="ri-qc__foot">
          <span className="ri-qc__hint">This question waits in the agent's terminal menu: answer it there.</span>
          <Button size="sm" icon={SquareTerminal} onClick={onOpenTerminal} data-testid="question-open-terminal">
            Open the terminal
          </Button>
        </div>
      )}
      {state === "closed" && <span className="ri-qc__hint">Not answered</span>}
      {state === "set_aside" && (
        <span className="ri-qc__hint" data-testid="question-set-aside">
          {SET_ASIDE_HINT}
        </span>
      )}
    </div>
  );
}

function QuestionLine({ question }: { question: NativeQuestionItem }) {
  return (
    <div className="ri-qc__line">
      {question.header && <span className="ri-qc__header">{question.header} ·</span>}
      <span className="ri-qc__text">{question.question}</span>
    </div>
  );
}

/** An option's preview, in Markdown: the table or mockup the agent put beside it in the dialog. */
function OptionPreview({ q, text }: { q: number; text: string | null }) {
  if (!text) return null;
  return (
    <div className="artifact-markdown ri-cv__md ri-qc__preview" data-testid={`question-preview-${q}`}>
      <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
        {text}
      </Markdown>
    </div>
  );
}

function OpenCard({
  runId,
  nodeId,
  iter,
  index,
  questions,
  onOpenTerminal,
}: {
  runId: string;
  nodeId: string;
  iter: number;
  index: number;
  questions: NativeQuestionItem[];
  onOpenTerminal?: () => void;
}) {
  const [picks, setPicks] = useState<QuestionPick[]>(() => questions.map(() => NO_PICK));
  const [sent, setSent] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Sent, and still no answer in the Transcript: the dialog may not have taken the keys.
  const [stale, setStale] = useState(false);
  useEffect(() => {
    if (!sent) return;
    const timer = setTimeout(() => setStale(true), SENT_GRACE_MS);
    return () => clearTimeout(timer);
  }, [sent]);
  const { pending, run } = usePending();
  const answers = nativeAnswers(questions, picks);
  const setPick = (q: number, pick: QuestionPick) => setPicks((all) => all.map((p, i) => (i === q ? pick : p)));

  const submit = () =>
    answers &&
    run(async () => {
      setError(null);
      try {
        await answerNativeQuestion(runId, nodeId, { iter, index, answers });
        setSent(true);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    });

  const locked = sent || pending;
  return (
    <div className="ri-cv__card ri-qc" data-state="open" data-testid="question-card">
      <div className="d-caps ri-cv__cardlabel ri-qc__label">Your input needed</div>
      {questions.map((question, q) => {
        const pick = picks[q] ?? NO_PICK;
        return (
          <fieldset key={q} className="ri-qc__q" disabled={locked}>
            <legend className="ri-qc__legend">
              <QuestionLine question={question} />
            </legend>
            <OptionPreview q={q} text={shownPreview(question, pick.choices[pick.choices.length - 1])} />
            <div className="ri-qc__chips" role="group" aria-label={question.question}>
              {question.options.map((option, o) => (
                <button
                  key={o}
                  type="button"
                  className="ri-chip"
                  role={question.multi_select ? "checkbox" : "radio"}
                  aria-checked={pick.choices.includes(o)}
                  onClick={() => setPick(q, clickOption(question, pick, o))}
                  data-testid={`question-chip-${q}-${o}`}
                >
                  <span className="ri-chip__label">{option.label}</span>
                  {option.description && <span className="ri-chip__desc">{option.description}</span>}
                </button>
              ))}
            </div>
            {takesOwnAnswer(question) ? (
              <TextInput
                className="ri-qc__other"
                placeholder="Other, or add a note…"
                aria-label={`Other answer to: ${question.question}`}
                value={pick.other}
                onChange={(e) => setPick(q, typeOther(question, pick, e.target.value))}
                data-testid={`question-other-${q}`}
              />
            ) : (
              <span className="ri-qc__hint" data-testid={`question-no-other-${q}`}>
                Pick an option. To add a note to it, answer in the terminal.
              </span>
            )}
          </fieldset>
        );
      })}
      <div className="ri-qc__foot">
        <Button
          tone="primary"
          onClick={submit}
          disabledReason={sent ? "Sent: the agent receives your answers" : answers ? undefined : INCOMPLETE}
          pending={pending && "Sending…"}
          data-testid="question-submit"
        >
          Submit answers
        </Button>
      </div>
      {stale && (
        <div className="ri-qc__foot" data-testid="question-stale">
          <span className="ri-qc__hint">Still open? The dialog may not have taken the answer: check it in the terminal.</span>
          <Button size="sm" icon={SquareTerminal} onClick={onOpenTerminal} data-testid="question-stale-terminal">
            Open the terminal
          </Button>
        </div>
      )}
      {error && (
        <div className="ri-qc__error" role="alert" data-testid="question-error">
          {error}
        </div>
      )}
    </div>
  );
}
