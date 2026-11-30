import AgentControl from "../../../settings/components/AgentControl";
import { inheritedFloor, instanceFloor } from "../../../settings/model/agentProfiles";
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
    pipelineSections, repoProject, promptAddedSkills, remoteUrl, settings, prefilledOpen, runEnv,
  } = form;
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
        <AgentControl
          choice={agentChoice}
          onChange={setAgentChoice}
          profiles={agentProfiles}
          catalog={harnessCatalog}
          inherited={inheritedFloor(agentProfiles, instanceFloor(settings))}
          label={mode === "trigger" ? "Agent — Trigger" : "Agent — New Run"}
          showLabel={false}
          testId="run-agent-control"
        />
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
