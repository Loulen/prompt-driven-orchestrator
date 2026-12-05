/**
 * « Start again » on a Run whose preparation failed (CORE-442): New Run
 * opens on what the Run was launched with, the operator corrects what made
 * it fail and launches it anew.
 */

import type { NewRunPrefill } from "../../shared/extensions/contract";
import type { RunState } from "../../shared/generated/RunState";

/** The Projet, the repositories (the primary first) and the prompt of `run`, as New Run takes them. */
export function startAgainPrefill(
  run: Pick<RunState, "project_id" | "target_repo" | "target_repos" | "input">,
): NewRunPrefill {
  const secondaries = (run.target_repos ?? []).map((pin) => pin.repo).filter((repo) => repo.trim() !== "");
  const repositories = run.target_repo ? [run.target_repo, ...secondaries] : [];
  return {
    ...(run.project_id ? { project: run.project_id } : {}),
    ...(repositories.length > 0 ? { repositories } : {}),
    ...(run.input ? { input: run.input } : {}),
  };
}
