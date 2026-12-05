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
