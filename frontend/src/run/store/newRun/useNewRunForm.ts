import { useCallback, useEffect, useMemo } from "react";
import { useEditStore } from "../../../pipeline/store/editStore";
import * as newRunForm from "../../model/newRunForm";
import { draftLaunch } from "../../../pipeline/model/versions";
import type { OpenIntent } from "../../model/openIntent";
import { useNewRunState } from "./useNewRunState";
import { useOpenIntentSeeding } from "./useOpenIntentSeeding";
import { useAttachments } from "./useAttachments";
import { useGuardLock } from "./useGuardLock";
import { useNewRunSubmit } from "./useNewRunSubmit";
import { usePipelineOffer } from "./usePipelineOffer";
import { useLaunchProject } from "./useLaunchProject";
import { useRepoClone } from "./useRepoClone";
import { usePrefillMarks } from "./usePrefillMarks";
import { useRunEnv } from "./useRunEnv";
import type { SectionFormHost } from "../../../shared/extensions/sectionForm";
import { inheritedChain, instanceFloor } from "../../../settings/model/agentProfiles";
import { useMyAgentDefault } from "../../../settings/store/useMyAgentDefault";
import { inheritedAgentText } from "../../model/inheritedAgent";
import { shownAgentChoice } from "../../model/runAgent";
import type { AgentChoice } from "../../../shared/generated/AgentChoice";

interface NewRunFormArgs {
  open: boolean;
  openIntent: OpenIntent;
  onClose: () => void;
  onCreated: (runId: string) => void;
  onTriggerSaved?: () => void;
  /** ADR-0081 (#31): the Save and Cancel of the `run/new` extension sections. */
  sections?: SectionFormHost;
}

/**
 * Everything `NewRunModal` holds besides its JSX: state, per-open effects, derived values
 * and handlers. The sub-hooks run in the order the component body declared them, so the
 * hook order, the effect timing and the memo deps are those of the pre-split component.
 */
export function useNewRunForm({ open, openIntent, onClose, onCreated, onTriggerSaved, sections }: NewRunFormArgs) {
  const state = useNewRunState(open);
  useOpenIntentSeeding(open, openIntent, state);
  // ACD-717: the guard the caller may not write stays as it is, and where it runs.
  const guard = useGuardLock(open, openIntent, state);
  // ADR-0087: the Projet the Run is launched in, first field of Where.
  const launch = useLaunchProject(open, openIntent, state, guard.repoRefusal !== undefined);
  const {
    selectedPipeline, setSelectedPipelineId, setPipelineChosen, overrides, setOverrides,
    setVarsOpen,
  } = state;

  // API 0.22: the fields an extension prefilled, each marked until its first
  // modification, and where the prefill comes from.
  const prefill = usePrefillMarks(open, openIntent, {
    name: state.autoName ? null : state.runName,
    project: state.projectId,
    repo: state.targetRepo,
    input: state.input,
  });

  // The Pipeline menu's sections, and the selection held to them. Opened
  // prefilled, the Pipeline stays the operator's choice: no default.
  const { repoProject, sections: pipelineSections } = usePipelineOffer(
    open,
    state,
    launch.launchProject,
    prefill.prefilled,
  );

  const variableEntries = useMemo(() => {
    if (!selectedPipeline) return [];
    return Object.entries(selectedPipeline.variables).sort(([a], [b]) =>
      a.localeCompare(b),
    );
  }, [selectedPipeline]);

  const overrideCount = useMemo(
    () => newRunForm.overrideCount(overrides, selectedPipeline),
    [overrides, selectedPipeline],
  );

  const handlePipelineChange = useCallback(
    (value: string) => {
      setSelectedPipelineId(value);
      setPipelineChosen(true);
      setOverrides({});
      setVarsOpen(false);
    },
    [setSelectedPipelineId, setPipelineChosen, setOverrides, setVarsOpen],
  );

  // ADR-0088: the open drafts a launch would leave out, and their Save.
  const openTabs = useEditStore((s) => s.openTabs);
  const listedPipelines = useEditStore((s) => s.pipelines);
  const saveTab = useEditStore((s) => s.save);
  const draftLaunchOf = useCallback(
    (pipelineId: string) => draftLaunch(pipelineId, openTabs, listedPipelines),
    [openTabs, listedPipelines],
  );
  const saveDraftVersion = useCallback(
    async (tabId: string) => {
      const saved = await saveTab(tabId, { new_version: true, keep_old: false });
      return saved ? (saved.id ?? tabId) : null;
    },
    [saveTab],
  );

  const handleOverrideChange = useCallback((key: string, value: string) => {
    setOverrides((prev) => ({ ...prev, [key]: value }));
  }, [setOverrides]);

  // Closing without launching is the sections' Cancel.
  const cancel = useCallback(() => {
    sections?.cancel();
    onClose();
  }, [sections, onClose]);
  const attachmentState = useAttachments(state, cancel);
  // CORE-382: the Run layer of the declared variables (Run mode only).
  const runEnv = useRunEnv(open, launch.runProjectId, state.mode);
  // CORE-381: what « Inherit » inherits below the Run tier — the Projet the daemon
  // launches in, then the caller's default (a Trigger's Runs take its last editor's:
  // the caller's too), then the instance — shown, never copied into the Run tier.
  const { profileId: myDefault } = useMyAgentDefault(open);
  const runProject = state.projects?.find((project) => project.id === launch.runProjectId) ?? null;
  const inheritedAgent = useMemo(
    () =>
      inheritedChain(
        state.agentProfiles,
        instanceFloor(state.settings),
        runProject ? { choice: runProject.agent_choice, harness: runProject.harness } : null,
        myDefault,
      ),
    [state.agentProfiles, state.settings, runProject, myDefault],
  );
  const inheritedAgentLine = inheritedAgentText(inheritedAgent, runProject?.name ?? null);
  // CORE-657: the row « Agent » shows the bare harness an edited Trigger stores, and any
  // choice made in it replaces that harness. The save reads `harness` and `agentChoice`,
  // never `shownAgent`: left untouched, the Trigger keeps what it stored.
  const { agentChoice, harness, settings, setAgentChoice, setHarness } = state;
  const shownAgent = useMemo(
    () => shownAgentChoice(agentChoice, harness, settings?.default_harness_model?.effective),
    [agentChoice, harness, settings],
  );
  const pickAgent = useCallback(
    (choice: AgentChoice) => {
      setAgentChoice(choice);
      setHarness("");
    },
    [setAgentChoice, setHarness],
  );
  const submit = useNewRunSubmit({ ...state, ...guard }, {
    primaryInProject: launch.primaryInProject,
    launchProject: launch.launchProject,
    ambiguousReason: launch.ambiguousReason,
    draftLaunchOf,
    saveDraftVersion,
    attachmentsOverLimit: attachmentState.attachmentsOverLimit,
    runEnv: state.mode === "run" ? runEnv.declared : [],
    envValid: state.mode !== "run" || runEnv.valid,
    onCreated,
    onClose,
    onTriggerSaved,
    saveSections: sections?.save,
    provideSections: sections?.provided,
  });

  // CORE-97: a URL as the target repository is cloned, then launched on.
  const clone = useRepoClone(open, state, launch.launchProject);
  const { repoValid, repoValidating, projects, targetRepo } = state;
  const { canLaunch, handleLaunch } = submit;
  useEffect(() => {
    // Waits for the clone to be validated, the Projets and the default Pipeline
    // in; then launches if the form may (else the user finishes it). Not for its
    // branches (CORE-515): the daemon cuts the Run from the default branch.
    if (clone.remoteUrl || projects === null) return;
    if (repoValid === null || repoValidating) return;
    if (!clone.takeLaunchAfterClone(targetRepo.trim())) return;
    if (canLaunch && repoValid) void handleLaunch();
  }, [clone, projects, targetRepo, repoValid, repoValidating, canLaunch, handleLaunch]);

  return {
    ...state,
    ...guard,
    ...launch,
    ...clone,
    repoProject,
    pipelineSections,
    prefillMarked: prefill.marked,
    prefillOrigin: prefill.origin,
    prefilledOpen: prefill.prefilled,
    variableEntries,
    overrideCount,
    handlePipelineChange,
    handleOverrideChange,
    runEnv,
    inheritedAgent,
    inheritedAgentLine,
    shownAgent,
    pickAgent,
    ...attachmentState,
    ...submit,
  };
}

export type NewRunForm = ReturnType<typeof useNewRunForm>;
