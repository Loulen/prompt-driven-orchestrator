/**
 * The words of a Run en préparation (CORE-441/442): its Runner prepares its
 * workspace (cloning, then provisioning) before its first node starts; and of
 * an Échec de préparation, when that preparation failed. A Run without a
 * repository is never said cloned: its Runner makes its folder.
 */

import type { PreparationFailure } from "../../shared/generated/PreparationFailure";
import type { RunPreparation } from "../../shared/generated/RunPreparation";
import type { RunStatus } from "../../shared/generated/RunStatus";

/** A Run en préparation: created, its Runner getting its workspace, nothing started yet. */
export function isPreparing(status: RunStatus | undefined | null): boolean {
  return status === "preparing";
}

/** « cloning… », « provisioning… », « making its folder… »: what its Runner does. */
function doing({ phase, no_repo }: RunPreparation): string {
  return phase === "cloning" && no_repo ? "making its folder…" : `${phase}…`;
}

/** The last segment of a repository's path or URL (« api » for `/src/acme/api.git`), `null` for none. */
export function repoLabel(repo: string | null | undefined): string | null {
  const segments = (repo ?? "").replace(/\.git\/?$/, "").split(/[/\\:]/).filter(Boolean);
  return segments.length > 0 ? segments[segments.length - 1] : null;
}

/** A row's second line: « Preparing on box-1 · cloning… ». */
export function preparationLine(preparation: RunPreparation | null | undefined): string {
  return preparation ? `Preparing on ${preparation.runner_name} · ${doing(preparation)}` : "Preparing";
}

/** The banner's title: « Preparing on box-1 · cloning api… », the repository named while it clones. */
export function preparationTitle(preparation: RunPreparation | null | undefined, repo?: string | null): string {
  if (!preparation) return "Preparing";
  const label = preparation.phase === "cloning" && !preparation.no_repo ? repoLabel(repo) : null;
  const what = label ? `${preparation.phase} ${label}…` : doing(preparation);
  return `Preparing on ${preparation.runner_name} · ${what}`;
}

/** What a Run en préparation says under its title: nothing started, when it starts, and that the page may be left. */
export function preparationText(preparation: RunPreparation | null | undefined): string {
  const ready = preparation?.no_repo ? "its folder" : "the repository";
  return `Nothing has started yet. The first node starts by itself when ${ready} is ready. You can leave this page: the Run keeps preparing.`;
}

/** What failed: « Clone », « Provisioning », « Preparation » when there was nothing to clone. */
function whatFailed({ phase, no_repo }: PreparationFailure): string {
  if (phase !== "cloning") return "Provisioning";
  return no_repo ? "Preparation" : "Clone";
}

/** « Clone failed on box-1 », « Provisioning failed on box-1 ». */
export function preparationFailureTitle(failure: PreparationFailure): string {
  return `${whatFailed(failure)} failed on ${failure.runner_name}`;
}

/** A Failed row's second line: « failed · clone failed: no token for git.example.com ». */
export function preparationFailureLine(failure: PreparationFailure): string {
  return `failed · ${whatFailed(failure).toLowerCase()} failed: ${failure.cause}`;
}

/** The cause, then the remedy when the failure gives one, a line each. */
export function preparationFailureDetail(failure: PreparationFailure): string {
  return failure.remedy ? `Cause: ${failure.cause}\nRemedy: ${failure.remedy}` : `Cause: ${failure.cause}`;
}
