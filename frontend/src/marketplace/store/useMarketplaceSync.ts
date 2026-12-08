import { useEffect } from "react";
import { subscribeInstalledExtensionsChanged } from "../../settings/store/useInstalledExtensions";
import { useMarketplaceStore } from "./marketplaceStore";

/**
 * Keep the Marketplace's listings read: once at mount, and again whenever the
 * daemon announces that the extensions changed (an install, a removal).
 */
export function useMarketplaceSync(active = true): void {
  const reload = useMarketplaceStore((s) => s.reload);
  useEffect(() => {
    if (!active) return;
    void reload();
    return subscribeInstalledExtensionsChanged(() => void reload());
  }, [active, reload]);
}
