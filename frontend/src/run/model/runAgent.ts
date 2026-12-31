/**
 * The agent a Run of New Run runs on, as its `run/new` sections receive it
 * (`RunNewContext.agent`, CORE-431): the harness the field Agent names, its
 * « Inherit » resolved as the daemon resolves it (the Projet, the caller's
 * default, the instance). `null` when it cannot be told yet: a profile the
 * list does not hold (deleted, or not read yet), an « Inherit » before the
 * profiles and the instance settings are read.
 */

import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { AgentProfile } from "../../shared/generated/AgentProfile";
import type { InheritedChain } from "../../settings/model/agentProfiles";

export function runAgentOf(
  choice: AgentChoice | null | undefined,
  /** The bare harness an edited Trigger round-trips (`""`: none). */
  legacyHarness: string,
  profiles: AgentProfile[],
  inherited: InheritedChain,
  /** The profiles and the instance settings are read: « Inherit » can be resolved. */
  read: boolean,
): string | null {
  if (choice?.mode === "custom" && choice.harness.trim()) return choice.harness.trim();
  if (choice?.mode === "profile") {
    return profiles.find((profile) => profile.id === choice.profile_id)?.harness ?? null;
  }
  if (legacyHarness.trim()) return legacyHarness.trim();
  return read ? inherited.combination.harness || null : null;
}

/**
 * What the row « Agent » shows (CORE-657): the explicit choice, which the daemon
 * makes win over the bare harness; else that harness (a Trigger's `--harness`) as
 * the combination it is launched with, the instance's default model included; else
 * « Inherit ». Display only: saved as a choice, it would freeze that model.
 */
export function shownAgentChoice(
  choice: AgentChoice | null | undefined,
  legacyHarness: string,
  /** The instance's default model per harness (absent until the settings load). */
  defaultModels: Record<string, string> | null | undefined,
): AgentChoice {
  if (choice && choice.mode !== "inherit") return choice;
  const harness = legacyHarness.trim();
  if (!harness) return { mode: "inherit" };
  return { mode: "custom", harness, model: defaultModels?.[harness] || null, effort: null };
}
