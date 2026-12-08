import { useCallback, useEffect, useState } from "react";
import type { ExtensionView } from "../../shared/generated/ExtensionView";
import { fetchInstalledExtensions } from "../api/installedExtensions";

/** What the list refreshes on: the daemon told that the extensions changed. */
const listeners = new Set<() => void>();

/** `extensions_changed` came on the live stream: every mounted list reads again. */
export function announceInstalledExtensionsChanged(): void {
  for (const listener of listeners) listener();
}

/** Run `listener` whenever the daemon announces a change; returns how to stop. */
export function subscribeInstalledExtensionsChanged(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/**
 * The extensions of the instance, read from the daemon, again whenever it
 * announces a change. `null` until the first answer; `error` when it fails.
 */
export function useInstalledExtensions(active = true) {
  const [extensions, setExtensions] = useState<ExtensionView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refresh = useCallback(async () => {
    try {
      setExtensions(await fetchInstalledExtensions());
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not read the extensions");
    }
  }, []);
  useEffect(() => {
    if (!active) return;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- async read, as the other lists.
    void refresh();
    listeners.add(refresh);
    return () => {
      listeners.delete(refresh);
    };
  }, [active, refresh]);
  return { extensions, error, refresh };
}
