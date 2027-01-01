import { useMemo, useRef, useState } from "react";
import { CircleHelp, ServerOff, TriangleAlert } from "lucide-react";
import type { AgentChoice } from "../../../shared/generated/AgentChoice";
import { Banner, Button, TextArea } from "../../../shared/ui/kit";
import { Modal } from "../../../shared/ui/kit/Modal";
import AgentControl from "../../../settings/components/AgentControl";
import { useMyAgentDefault } from "../../../settings/store/useMyAgentDefault";
import { useAgentProfiles } from "../../../settings/store/useAgentProfiles";
import { useInstanceAgent } from "../../store/useInstanceAgent";
import { useSupportAgent } from "../../store/supportAgentStore";
import { useSupportCheck } from "../../store/useSupportCheck";
import {
  choiceCombination,
  choiceLabel,
  enterNote,
  initialChoice,
  installedCatalog,
  offeredCatalog,
  refusalBanner,
  runnableProfiles,
} from "../../model/supportAgent";

/**
 * « Open support agent »: the agent (a profile, or a custom combination, on a
 * harness installed here, or any one when Runners are provided; the last choice
 * preselected) and an optional question. Enter opens with the choice shown. An
 * agent no Runner would take is refused before the question is written, and why
 * is said. With an agent open, the window
 * says that opening another ends its conversation, and offers to ask the open
 * one instead.
 */
export default function SupportAgentDialog({
  question: initialQuestion,
  choice: initialPick,
}: {
  question: string;
  /** The agent of an opening that failed: picked again. */
  choice?: AgentChoice;
}) {
  const status = useSupportAgent((s) => s.status);
  const pending = useSupportAgent((s) => s.pending);
  const hide = useSupportAgent((s) => s.hideDialog);
  const open = useSupportAgent((s) => s.open);
  const ask = useSupportAgent((s) => s.ask);
  const { profiles: allProfiles, loaded: profilesLoaded } = useAgentProfiles(true);
  const { catalog: instanceCatalog, loaded: catalogLoaded } = useInstanceAgent();
  const runnersProvided = !!status?.runners_provided;
  const fullCatalog = useMemo(() => offeredCatalog(instanceCatalog, runnersProvided), [instanceCatalog, runnersProvided]);
  // CORE-381: without a last choice, the window opens on the Défaut of the Actor.
  const { profileId: myDefault, loaded: myDefaultLoaded } = useMyAgentDefault();
  // Until all answer, the last choice cannot be told runnable: nothing opens.
  const loaded = profilesLoaded && catalogLoaded && myDefaultLoaded;
  const catalog = useMemo(() => installedCatalog(fullCatalog), [fullCatalog]);
  const profiles = useMemo(() => runnableProfiles(allProfiles, fullCatalog), [allProfiles, fullCatalog]);

  const [picked, setPicked] = useState<AgentChoice | null>(initialPick ?? null);
  const choice = picked ?? (loaded ? initialChoice(status?.last_choice, allProfiles, fullCatalog, myDefault) : null);
  const { runner, refusal: refused } = useSupportCheck(choice);
  const refusal = refused && refusalBanner(refused);
  const [question, setQuestion] = useState(initialQuestion);
  // A question the window opens with is typed on from its end (CORE-536: the
  // Pipeline assistant leaves the question to finish); once, so a click keeps its caret.
  const caretPlaced = useRef(false);
  const asking = question.trim().length > 0;
  const openAgent = status?.alive ? status.agent : null;
  const openName = openAgent?.harness ?? "the agent";

  const submit = () => {
    // The store's flag, not this render's: a second Enter before the re-render opens nothing.
    if (!choice || refusal || useSupportAgent.getState().pending) return;
    const { harness, model } = choiceCombination(choice, allProfiles);
    void open(choice, question, !!status?.alive, { agent: { harness, model: model ?? null }, runner });
  };
  const askOpen = () => {
    if (asking) void ask(question.trim());
    else {
      hide();
      useSupportAgent.getState().expand();
    }
  };

  return (
    <Modal
      size="s"
      icon={<CircleHelp size={14} strokeWidth={1.5} aria-hidden />}
      title="Open support agent"
      onClose={hide}
      onSubmit={submit}
      data-testid="support-agent-dialog"
      footerNote={
        status?.alive || !loaded
          ? undefined
          : enterNote(status?.last_choice, allProfiles, fullCatalog, myDefault, picked !== null)
      }
      actions={
        <>
          <Button onClick={hide}>Cancel</Button>
          {status?.alive && (
            <Button onClick={askOpen} disabled={pending} data-testid="support-agent-ask-open">
              {asking ? `Ask ${openName} instead` : `Back to ${openName}`}
            </Button>
          )}
          <Button
            tone="primary"
            onClick={submit}
            disabled={!choice || pending}
            disabledReason={refusal?.title}
            data-testid="support-agent-submit"
          >
            {status?.alive ? `Close ${openName} and open` : asking ? "Ask" : "Open"}
          </Button>
        </>
      }
    >
      <div className="sa-form">
        {status?.alive && (
          <Banner
            tone="awaiting"
            icon={TriangleAlert}
            title={`${openName} is open`}
            text={`Opening ${choiceLabel(choice, allProfiles)} ends its conversation.`}
          />
        )}
        {refusal && <Banner tone="failed" wrap icon={ServerOff} title={refusal.title} text={refusal.text} />}
        <div className="sa-form__field">
          <span className="sa-form__label">Agent</span>
          {!loaded ? (
            <span className="sa-none">Loading the agents…</span>
          ) : choice ? (
            <AgentControl
              choice={choice}
              onChange={setPicked}
              profiles={profiles}
              catalog={catalog}
              inherited={choiceCombination(choice, allProfiles)}
              allowInherit={false}
              showLabel={false}
              label="Agent"
              testId="support-agent-choice"
            />
          ) : (
            <span className="sa-none">No harness is installed on this machine.</span>
          )}
        </div>
        <div className="sa-form__field">
          <label className="sa-form__label" htmlFor="support-agent-question">
            Question
          </label>
          <TextArea
            id="support-agent-question"
            data-autofocus
            rows={4}
            value={question}
            placeholder="Optional: ask it now, or open it and ask later"
            onChange={(e) => setQuestion(e.target.value)}
            onFocus={(e) => {
              if (caretPlaced.current) return;
              caretPlaced.current = true;
              const end = e.currentTarget.value.length;
              e.currentTarget.setSelectionRange(end, end);
            }}
            onKeyDown={(e) => {
              // Enter opens; Shift+Enter starts a new line.
              // Ctrl+Enter is the window's own (it submits once, from the Modal).
              if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                submit();
              }
            }}
            data-testid="support-agent-question"
          />
        </div>
      </div>
    </Modal>
  );
}
