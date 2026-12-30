/**
 * The gate of New Run's « Run » button, split out of `useNewRunSubmit`: whether the Run may
 * launch, and the one reason the disabled button spells out. Pure over the form's verdicts.
 * CORE-383: a Run without repository needs no repository (nor its provisioning), only a
 * Projet.
 */

import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import { canLaunch as formCanLaunch, noRepoBlockReason } from "./newRunForm";

export interface RunLaunchGateInput {
  /** « No repository » chosen, in run mode. */
  noRepo: boolean;
  projectId: string | null;
  /** The Projet the Run is launched in, for the « not one of its repositories » reason. */
  launchProject: { name: string } | null;
  targetRepo: string;
  repoValid: boolean | null;
  repoError: string | null;
  /** ADR-0087: the primary repository is one of the chosen Projet's (or no Projet is chosen). */
  primaryInProject: boolean;
  /** In no Projet, why the repository needs its Projet named. */
  ambiguousReason?: string;
  selectedPipeline: PipelineListEntry | undefined;
  hasRequiredPrompt: boolean;
  missingProfile: boolean;
  sandboxDoomed: boolean;
  /** Why the Run would be refused for its Sandbox, if it would. */
  sandboxRefusal: string | null;
  secondariesReady: boolean;
  provisioningValid: boolean;
  provisioningBlockReason?: string;
  envValid: boolean;
  attachmentsOverLimit: boolean;
}

export interface RunLaunchGate {
  canLaunch: boolean;
  /** Why the disabled « Run » is disabled, when the form can name it. */
  launchBlockReason: string | undefined;
  /** ADR-0087: the repository typed is not one of the chosen Projet's. */
  outsideProjectReason: string | undefined;
  /** CORE-383: a Run without repository and no Projet chosen. */
  noRepoReason: string | undefined;
}

export function runLaunchGate(input: RunLaunchGateInput): RunLaunchGate {
  const { noRepo, launchProject, primaryInProject, ambiguousReason, repoValid, repoError, provisioningValid } = input;
  const noRepoReason = noRepo ? noRepoBlockReason(input.projectId) : undefined;
  const canLaunch =
    !input.sandboxRefusal &&
    (noRepo || provisioningValid) &&
    input.envValid &&
    !input.attachmentsOverLimit &&
    formCanLaunch({
      repoValid,
      selectedPipeline: input.selectedPipeline,
      hasRequiredPrompt: input.hasRequiredPrompt,
      missingProfile: input.missingProfile,
      sandboxDoomed: input.sandboxDoomed,
      // #465: every non-empty secondary must have resolved before Launch.
      secondariesReady: input.secondariesReady,
      noRepo,
    }) &&
    (noRepo ? !noRepoReason : primaryInProject && !ambiguousReason);
  // ADR-0087: a Run launched in a Projet works in one of its repositories. An
  // empty field names no repository: it is not outside the Projet.
  const typed = input.targetRepo.trim();
  const outsideProjectReason =
    launchProject && !primaryInProject && typed !== ""
      ? `${typed} is not a repository of ${launchProject.name}.`
      : undefined;
  // Notion #7: the reason the disabled Launch spells out; a path refused on its own gives the field's.
  const repoReason = repoValid === false && repoError ? repoError : (outsideProjectReason ?? ambiguousReason);
  const refusal = input.sandboxRefusal ?? undefined;
  const launchBlockReason = noRepo
    ? (noRepoReason ?? refusal)
    : (repoReason ?? refusal ?? (provisioningValid ? undefined : input.provisioningBlockReason));
  return { canLaunch, launchBlockReason, outsideProjectReason, noRepoReason };
}
