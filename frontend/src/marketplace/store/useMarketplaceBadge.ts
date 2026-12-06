import { updatesAvailable } from "../model/listing";
import { useMarketplaceStore } from "./marketplaceStore";
import { useMarketplaceSync } from "./useMarketplaceSync";

/** The Marketplace icon's badge: the installed extensions that have an update. */
export function useMarketplaceBadge(): number {
  useMarketplaceSync();
  return updatesAvailable(useMarketplaceStore((s) => s.listings));
}
