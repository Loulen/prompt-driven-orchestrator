/**
 * The Projet as the UI reads it: the generated wire type, with the agentic
 * profile and the skills selection it carries typed by the contexts that own
 * them (the workspace stores them without reading them).
 */

import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { Project as ProjectOf } from "../../shared/generated/Project";
import type { RepoRole } from "../../shared/generated/RepoRole";
import type { SkillRef } from "../../shared/generated/SkillRef";

export type Project = ProjectOf<AgentChoice, SkillRef>;
export type { RepoRole };

/**
 * The Rôle de dépôt of `path` in `project` (CONTEXT.md), read from its launch
 * defaults (`primary_repo`, `included`); `null` when it is not a member.
 */
export function repoRoleOf(project: Pick<Project, "members" | "primary_repo" | "included">, path: string): RepoRole | null {
  if (!project.members.includes(path)) return null;
  if (project.primary_repo === path) return "primary";
  const included = (project.included ?? []).find((repo) => repo.path === path);
  if (!included) return "not_included";
  return included.read_only ? "included_read_only" : "included_read_write";
}

/**
 * The branche source `path` fixes in `project` (ADR draft-la-branche-source-
 * par-defaut-est-distante); `undefined` takes the default branch of its remote.
 */
export function memberBranchOf(
  project: Pick<Project, "members" | "source_branches"> | null | undefined,
  path: string,
): string | undefined {
  if (!project || !project.members.includes(path)) return undefined;
  return (project.source_branches ?? []).find((fixed) => fixed.path === path)?.branch;
}
