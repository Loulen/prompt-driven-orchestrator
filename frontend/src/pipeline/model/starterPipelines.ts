/**
 * The Pipelines de démarrage (CONTEXT.md, CORE-518) as the « Set up starter
 * pipelines » window shows them: the five templates of the seeded skill
 * `pdo-starter-pipelines`, in the order the agent proposes them, and those an
 * earlier setup already imported.
 */

import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { Project } from "../../workspace/model/project";

/** The five starter pipelines, by the name their template gives them. */
export const STARTER_PIPELINES = [
  "simple-conversation",
  "simple-bugfix",
  "pr-review",
  "implement-loop",
  "grill-orchestrate",
] as const;

export type StarterPipeline = (typeof STARTER_PIPELINES)[number];

/**
 * The starter pipelines the registry already holds, in the order above: a
 * pipeline counts when it bears a starter's name (its template fixes it; the
 * agent fills only the prompts), or a copy of it (`implement-loop (2)`). Read
 * from the pipeline list, so a pipeline renamed since is not counted.
 */
export function existingStarters(pipelines: Pick<PipelineListEntry, "name">[]): StarterPipeline[] {
  const names = new Set(pipelines.map((p) => p.name.replace(/ \(\d+\)$/, "")));
  return STARTER_PIPELINES.filter((name) => names.has(name));
}

/**
 * The repository a launch in `project` reads: its chosen default primary
 * while it is still a member, else its first member; `null` without members.
 * Mirrors `Project::default_primary`, which the setup route reads.
 */
export function defaultPrimary(project: Pick<Project, "members" | "primary_repo"> | null | undefined): string | null {
  if (!project) return null;
  const chosen = project.primary_repo;
  if (chosen && project.members.includes(chosen)) return chosen;
  return project.members[0] ?? null;
}

/** Why « Set up » is held, as a key of the window's texts; `null` when it may launch. */
export type SetUpHold =
  | "readingProjects"
  | "createProjectFirst"
  | "noProjectOffered"
  | "pickProject"
  | "noRepository"
  | "readingBranches"
  | null;

export function setUpHold({
  projectCount,
  offeredCount,
  project,
  readingBranches,
}: {
  /** The Projets listed; `null` while they are read (or could not be). */
  projectCount: number | null;
  /** Those where the caller may create a Run. */
  offeredCount: number;
  project: Pick<Project, "members" | "primary_repo"> | null;
  readingBranches: boolean;
}): SetUpHold {
  if (projectCount === null) return "readingProjects";
  if (projectCount === 0) return "createProjectFirst";
  if (offeredCount === 0) return "noProjectOffered";
  if (!project) return "pickProject";
  if (!defaultPrimary(project)) return "noRepository";
  if (readingBranches) return "readingBranches";
  return null;
}
