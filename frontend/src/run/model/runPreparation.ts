/**
 * The words of a Run en préparation (CORE-441/442): its Runner prepares its
 * workspace (cloning, then provisioning) before its first node starts; and of
 * an Échec de préparation, when that preparation failed.
 */

import type { PreparationFailure } from "../../shared/generated/PreparationFailure";
import type { PreparationPhase } from "../../shared/generated/PreparationPhase";
import type { RunPreparation } from "../../shared/generated/RunPreparation";
import type { RunStatus } from "../../shared/generated/RunStatus";

/** A Run en préparation: created, its Runner getting its workspace, nothing started yet. */
export function isPreparing(status: RunStatus | undefined | null): boolean {
  return status === "preparing";
}

/** « cloning… », « provisioning… »: the phase, under way. */
export function phaseWord(phase: PreparationPhase): string {
  return `${phase}…`;
}

/** The last segment of a repository's path or URL (« api » for `/src/acme/api.git`), `null` for none. */
export function repoLabel(repo: string | null | undefined): string | null {
  const segments = (repo ?? "").replace(/\.git\/?$/, "").split(/[/\\:]/).filter(Boolean);
  return segments.length > 0 ? segments[segments.length - 1] : null;
}

/** A row's second line: « Preparing on box-1 · cloning… ». */
export function preparationLine(preparation: RunPreparation | null | undefined): string {
  return preparation ? `Preparing on ${preparation.runner_name} · ${phaseWord(preparation.phase)}` : "Preparing";
}

/** The banner's title: « Preparing on box-1 · cloning api… », the repository named while it clones. */
export function preparationTitle(preparation: RunPreparation | null | undefined, repo?: string | null): string {
  if (!preparation) return "Preparing";
  const label = preparation.phase === "cloning" ? repoLabel(repo) : null;
  const what = label ? `${preparation.phase} ${label}…` : phaseWord(preparation.phase);
  return `Preparing on ${preparation.runner_name} · ${what}`;
}

/** What a Run en préparation says under its title: nothing started, when it starts, and that the page may be left. */
export const PREPARATION_TEXT =
  "Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.";

/** « Clone failed on box-1 », « Provisioning failed on box-1 ». */
export function preparationFailureTitle(failure: PreparationFailure): string {
  const what = failure.phase === "cloning" ? "Clone" : "Provisioning";
  return `${what} failed on ${failure.runner_name}`;
}

/** A Failed row's second line: « failed · clone failed: no token for git.example.com ». */
export function preparationFailureLine(failure: PreparationFailure): string {
  const what = failure.phase === "cloning" ? "clone failed" : "provisioning failed";
  return `failed · ${what}: ${failure.cause}`;
}

/** The cause, then the remedy when the failure gives one, a line each. */
export function preparationFailureDetail(failure: PreparationFailure): string {
  return failure.remedy ? `Cause: ${failure.cause}\nRemedy: ${failure.remedy}` : `Cause: ${failure.cause}`;
}
