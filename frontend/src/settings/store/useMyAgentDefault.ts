import { useCallback, useEffect, useState } from "react";
import { fetchAgentDefault, saveAgentDefault } from "../api/agentDefault";

export const AGENT_DEFAULT_CHANGED = "pdo:agent-default-changed";

/**
 * The caller's Défaut d'un Acteur (CORE-381), read from the daemon (it follows
 * the Actor from one device to another), and its change. Every open surface
 * (New Run) reads it again when it changes here.
 */
export function useMyAgentDefault(enabled = true) {
  const [profileId, setProfileId] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    fetchAgentDefault()
      .then((read) => {
        setProfileId(read.profile_id ?? null);
        setError(null);
      })
      .catch((cause) => {
        setError(cause instanceof Error ? cause.message : "Failed to read your default agent profile");
      })
      .finally(() => setLoaded(true));
  }, []);

  useEffect(() => {
    if (!enabled) return;
    let live = true;
    fetchAgentDefault()
      .then((read) => {
        if (live) setProfileId(read.profile_id ?? null);
      })
      .catch((cause) => {
        if (live) setError(cause instanceof Error ? cause.message : "Failed to read your default agent profile");
      })
      .finally(() => {
        if (live) setLoaded(true);
      });
    window.addEventListener(AGENT_DEFAULT_CHANGED, refresh);
    return () => {
      live = false;
      window.removeEventListener(AGENT_DEFAULT_CHANGED, refresh);
    };
  }, [enabled, refresh]);

  const choose = useCallback(async (next: string | null) => {
    const kept = await saveAgentDefault(next);
    setProfileId(kept.profile_id ?? null);
    setError(null);
    window.dispatchEvent(new Event(AGENT_DEFAULT_CHANGED));
  }, []);

  return { profileId, loaded, error, choose };
}
