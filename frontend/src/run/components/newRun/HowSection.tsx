import { Fragment, type ReactNode } from "react";
import { TriangleAlert, UserRound } from "lucide-react";
import AgentControl from "../../../settings/components/AgentControl";
import HarnessSelect from "../../../harness/components/HarnessSelect";
import SkillSelector from "../../../skill/components/SkillSelector";
import FormRow from "../../../shared/ui/FormRow";
import PipelineSelect from "./PipelineSelect";
import SandboxField from "./SandboxField";
import EnvField from "./EnvField";
import type { NewRunForm } from "../../store/newRun/useNewRunForm";

/** ── HOW ── the pipeline, the sandbox, the agent, the skills and the Run's environment. */
export default function HowSection({ form, onManageStagingProfiles }: { form: NewRunForm; onManageStagingProfiles?: () => void }) {
  const {
    pipelines, selectedPipelineId, repoValid, mode, harness, setHarness,
    agentChoice, setAgentChoice, skills, setSkills, agentProfiles, skillBank,
    inheritedSkillTiers, handlePipelineChange, harnessCatalog, instanceDefaultHarness,
    pipelineSections, repoProject, promptAddedSkills, remoteUrl, prefilledOpen, runEnv,
    inheritedAgent: chain, inheritedAgentLine: inheritedText,
  } = form;
  const inheriting = !agentChoice || agentChoice.mode === "inherit";
  return (
    <>
      <FormRow label="Pipeline" htmlFor="pipeline-select">
        {/* #822: the app's own menu, not a `<select>` — see `PipelineSelect`.
            Both dead ends (no repo yet, a repo with no pipelines) disable the
            trigger and say which one it is. */}
        <PipelineSelect
          pipelines={repoValid ? pipelines : []}
          sections={pipelineSections}
          project={repoProject}
          value={selectedPipelineId}
          onChange={handlePipelineChange}
          disabled={!repoValid || pipelines.length === 0}
          // Opened prefilled: the first required field left empty takes the focus.
          takeFocus={prefilledOpen && !selectedPipelineId}
          placeholder={
            remoteUrl
              ? "After the clone"
              : !repoValid
                ? "Choose a repository first"
                : pipelines.length === 0
                  ? "No pipeline"
                  : "Choose a pipeline"
          }
        />
      </FormRow>

      {/* Sandbox (#410/#432/#452): the instance default, `off`, or one of the
          instance's staging profiles. */}
      <SandboxField form={form} onManageStagingProfiles={onManageStagingProfiles} />

      <FormRow label="Agent" title={mode === "trigger" ? "Every fired Run, free nodes only" : "Every free node of the Run"}>
        <div className="ln-col ln-grow">
          <AgentControl
            choice={agentChoice}
            onChange={setAgentChoice}
            profiles={agentProfiles}
            catalog={harnessCatalog}
            inherited={chain.combination}
            inheritedSummary={inheritedText.summary}
            inheritedTitle={inheritedText.title}
            label={mode === "trigger" ? "Agent — Trigger" : "Agent — New Run"}
            showLabel={false}
            testId="run-agent-control"
          />
          {inheriting && inheritedText.help && (
            <span
              className={inheritedText.warn ? "ln-faint ln-defaults ln-note--await" : "ln-faint ln-defaults"}
              data-testid="run-agent-inherited"
              title={inheritedText.title}
            >
              {inheritedText.warn ? (
                <TriangleAlert size={12} strokeWidth={1.5} aria-hidden />
              ) : (
                <UserRound size={12} strokeWidth={1.5} aria-hidden />
              )}
              <span>{emphasise(inheritedText.help, [chain.profileName, "your default"])}</span>
            </span>
          )}
        </div>
        {/* The bare harness value an edited Trigger round-trips: kept mounted,
            out of sight, of the tab order and of the accessibility tree. */}
        <div className="d-sr" aria-hidden inert>
          <HarnessSelect
            id="harness-select"
            data-testid="harness-select"
            value={harness}
            onChange={setHarness}
            catalog={harnessCatalog}
            inheritLabel="Use instance default"
            inheritHint={mode === "run" ? (instanceDefaultHarness ?? undefined) : undefined}
          />
        </div>
      </FormRow>

      {/* #669/ADR-0062: the Run tier of the skills selection, on top of the
          instance's and the Projet's; a Trigger stores it for every fired Run. */}
      <FormRow label="Skills" title="Added to every node, on top of the instance and project tiers">
        <SkillSelector
          tier="run"
          own={skills}
          onChange={setSkills}
          inherited={inheritedSkillTiers}
          bank={skillBank}
          label={mode === "trigger" ? "Skills — Trigger" : "Skills — New Run"}
          showLabel={false}
          testId="run-skill-selector"
          added={promptAddedSkills}
        />
      </FormRow>

      {/* CORE-382: the Run layer of the declared variables; a Trigger carries none. */}
      {mode === "run" && <EnvField env={runEnv} />}
    </>
  );
}

/** `text` with the first occurrence of each of `words` in bold. */
function emphasise(text: string, words: (string | undefined)[]): ReactNode {
  let parts: ReactNode[] = [text];
  for (const word of words) {
    if (!word) continue;
    let done = false;
    parts = parts.flatMap((part) => {
      if (done || typeof part !== "string") return [part];
      const at = part.indexOf(word);
      if (at < 0) return [part];
      done = true;
      return [part.slice(0, at), <b key={word}>{word}</b>, part.slice(at + word.length)];
    });
  }
  return parts.map((part, index) => <Fragment key={index}>{part}</Fragment>);
}
