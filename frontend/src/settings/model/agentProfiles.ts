import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { AgentCombination, InstanceSettings } from "./settings";
import type { AgentProfile } from "../../shared/generated/AgentProfile";

/** The reserved id of the instance's floor profile (ADR-0057 ¶3). */
export const DEFAULT_PROFILE_ID = "default";

/** A node's legacy harness fields (pre-#563 YAML): its pin and its
 *  per-harness `{model, effort}` entries. */
export interface NodeHarnessEntries {
  pin_harness?: string | null;
  harnesses?: Record<string, { model?: string | null; effort?: string | null } | undefined> | null;
}

/** The instance's tier, as `GET /settings` serves it: its own choice, its
 *  legacy default harness and its default model per harness. */
export interface InstanceFloor {
  choice?: AgentChoice | null;
  defaultHarness?: string | null;
  defaultModels?: Record<string, string> | null;
}

/** The instance's tier out of its settings (absent until they load). */
export function instanceFloor(
  settings?: Pick<InstanceSettings, "default_harness" | "default_harness_model" | "agent_choice"> | null,
): InstanceFloor {
  return {
    choice: settings?.agent_choice,
    defaultHarness: settings?.default_harness?.effective,
    defaultModels: settings?.default_harness_model?.effective,
  };
}

/** What « Inherit » falls to when every tier above is transparent, as the
 *  daemon resolves it (`agent_choice::resolve`): a node's legacy pin first,
 *  then the instance's own choice when it names a profile that exists or a
 *  custom combination, else its legacy default harness, else the Default
 *  profile, edited or not, else `claude` until the profiles load.
 *
 *  A pin or the default harness runs on the node's own entry for it, its model
 *  else the instance's default model for that harness. At the Default profile,
 *  the node's entry for the profile's harness lays its fields over the
 *  profile's. An instance's choice wins whole. */
export function inheritedFloor(
  profiles: AgentProfile[],
  instance: InstanceFloor = {},
  node?: NodeHarnessEntries,
): AgentCombination {
  const entry = (harness: string) => node?.harnesses?.[harness];
  const legacy = (harness: string): AgentCombination => ({
    harness,
    model: entry(harness)?.model || instance.defaultModels?.[harness] || null,
    effort: entry(harness)?.effort || null,
  });
  if (node?.pin_harness) return legacy(node.pin_harness);
  const choice = instance.choice;
  if (choice?.mode === "custom" && choice.harness.trim()) {
    return { harness: choice.harness, model: choice.model ?? null, effort: choice.effort ?? null };
  }
  if (choice?.mode === "profile") {
    const named = profiles.find((candidate) => candidate.id === choice.profile_id);
    if (named) return { harness: named.harness, model: named.model ?? null, effort: named.effort ?? null };
  }
  if (instance.defaultHarness) return legacy(instance.defaultHarness);
  const floor = profiles.find((candidate) => candidate.id === DEFAULT_PROFILE_ID);
  const harness = floor?.harness ?? "claude";
  const own = entry(harness);
  return { harness, model: own?.model || floor?.model || null, effort: own?.effort || floor?.effort || null };
}

export function combinationLabel(value: AgentCombination): string {
  return [value.harness, value.model || "—", value.effort || "—"].join(" · ");
}

export function resolveAgentChoice(
  choice: AgentChoice | null | undefined,
  profiles: AgentProfile[],
  inherited: AgentCombination,
): { combination: AgentCombination; profile?: AgentProfile; brokenId?: string } {
  if (!choice || choice.mode === "inherit") return { combination: inherited };
  if (choice.mode === "custom") return { combination: choice };
  const profile = profiles.find((candidate) => candidate.id === choice.profile_id);
  return profile
    ? { combination: profile, profile }
    : { combination: inherited, brokenId: choice.profile_id };
}

/** The tiers New Run inherits from, coarsest last (CORE-381). */
export type InheritedTier = "project" | "actor" | "instance";

/** What « Inherit » falls to for a Run, below its own tier: the Projet's
 *  choice (or its legacy harness), then the Défaut of the Actor, then the
 *  instance — as the daemon resolves it. `profileName` names the profile the
 *  winning tier points at; `actorDeleted` says the Défaut names a profile
 *  deleted since (the resolution went on to the next tier). */
export interface InheritedChain {
  combination: AgentCombination;
  tier: InheritedTier;
  profileName?: string;
  actorDeleted: boolean;
  /** The Défaut of the Actor's profile, named even when a finer tier wins,
   *  so the chain's tooltip says it is set (CORE-381). */
  actorProfileName?: string;
}

export interface ProjectTier {
  choice?: AgentChoice | null;
  harness?: string | null;
}

export function inheritedChain(
  profiles: AgentProfile[],
  instance: InstanceFloor = {},
  project: ProjectTier | null = null,
  actorDefault: string | null = null,
): InheritedChain {
  const named = (id: string) => profiles.find((candidate) => candidate.id === id);
  const of = (profile: AgentProfile): AgentCombination => ({
    harness: profile.harness,
    model: profile.model ?? null,
    effort: profile.effort ?? null,
  });
  const actorProfile = actorDefault ? named(actorDefault) : undefined;
  // Deleted only once the profiles are read: an empty list is « not yet ».
  const actorDeleted = actorDefault !== null && profiles.length > 0 && !actorProfile;
  const actorProfileName = actorProfile?.name;
  const choice = project?.choice;
  if (choice?.mode === "custom" && choice.harness.trim()) {
    return {
      combination: { harness: choice.harness, model: choice.model ?? null, effort: choice.effort ?? null },
      tier: "project",
      actorDeleted,
      actorProfileName,
    };
  }
  if (choice?.mode === "profile") {
    const profile = named(choice.profile_id);
    if (profile) return { combination: of(profile), tier: "project", profileName: profile.name, actorDeleted, actorProfileName };
  }
  if (project?.harness) {
    return {
      combination: { harness: project.harness, model: instance.defaultModels?.[project.harness] || null, effort: null },
      tier: "project",
      actorDeleted,
      actorProfileName,
    };
  }
  if (actorProfile) return { combination: of(actorProfile), tier: "actor", profileName: actorProfile.name, actorDeleted, actorProfileName };
  const instanceProfile = instance.choice?.mode === "profile" ? named(instance.choice.profile_id) : undefined;
  return {
    combination: inheritedFloor(profiles, instance),
    tier: "instance",
    profileName: instanceProfile?.name,
    actorDeleted,
  };
}

/** The chain's tiers, coarsest first, as the precedence chips read. */
export const PRECEDENCE = ["Instance", "You", "Project", "Run", "Node"] as const;
