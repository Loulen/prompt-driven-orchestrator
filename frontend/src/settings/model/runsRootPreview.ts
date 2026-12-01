/**
 * Settings › Sandbox & worktrees › Runs root (CORE-383): where a new Run's folder goes,
 * as the preview under the field reads it. Pure — the same layout the daemon applies:
 * a root set, a Run of `<repo>` lives in `<root>/<repo folder name>/<run id>/` and a Run
 * without repository in `<root>/<run id>/work/`; none set, the Run lives in its repository
 * (`<repo>/.pdo/runs/<run id>/`) and a Run without repository under `~/.pdo/runs/`.
 */

import { baseName } from "../../lib/homePath";
import { storedFolder } from "./draft";

/** The repository name the preview uses when no repository is known. */
export const PREVIEW_REPO_PLACEHOLDER = "<repo>";

const RUN_ID = "<run id>";

export interface RunsRootPreview {
  /** The folder of a new Run of the repository. */
  repoRun: string;
  /** The folder a Run without repository works in. */
  noRepoRun: string;
}

/** The two folders the preview shows for the root as typed (`""` is none). */
export function runsRootPreview(root: string, repoName: string): RunsRootPreview {
  const folder = storedFolder(root);
  if (folder === "") {
    return { repoRun: `${repoName}/.pdo/runs/${RUN_ID}/`, noRepoRun: `~/.pdo/runs/${RUN_ID}/work/` };
  }
  const base = folder.endsWith("/") ? folder : `${folder}/`;
  return { repoRun: `${base}${repoName}/${RUN_ID}/`, noRepoRun: `${base}${RUN_ID}/work/` };
}

/** The repository the preview names: the first Projet's primary, else its first member,
 *  else a placeholder. */
export function previewRepoName(projects: { primary_repo?: string | null; members: string[] }[]): string {
  const withPrimary = projects.find((p) => p.primary_repo);
  const path = withPrimary?.primary_repo ?? projects.find((p) => p.members.length > 0)?.members[0];
  return path ? baseName(path) : PREVIEW_REPO_PLACEHOLDER;
}
