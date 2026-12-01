import type { ActorAgentDefault } from "../../shared/generated/ActorAgentDefault";
import { request } from "../../shared/http/client";

/** The caller's Défaut d'un Acteur (CORE-381); `profile_id: null` while it chose none. */
export function fetchAgentDefault(): Promise<ActorAgentDefault> {
  return request<ActorAgentDefault>("GET", "/actors/me/agent-default");
}

/** Replace the caller's Défaut: a named profile of the instance, or none. */
export function saveAgentDefault(profileId: string | null): Promise<ActorAgentDefault> {
  return request<ActorAgentDefault>("PUT", "/actors/me/agent-default", {
    body: { profile_id: profileId },
    label: "Saving your default agent profile",
  });
}
