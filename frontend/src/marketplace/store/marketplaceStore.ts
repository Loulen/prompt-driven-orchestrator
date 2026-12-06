import { create } from "zustand";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { fetchMarketplace } from "../api/marketplace";

interface MarketplaceState {
  /** What the Sources publish; `null` until the first answer. */
  listings: ExtensionListing[] | null;
  error: string | null;
  reload: () => Promise<void>;
}

/**
 * The Marketplace's listings, shared by the top bar's badge and the surface.
 * A Source that cannot be read is not here: its error is Settings' to say.
 */
export const useMarketplaceStore = create<MarketplaceState>((set) => ({
  listings: null,
  error: null,
  reload: async () => {
    try {
      set({ listings: await fetchMarketplace(), error: null });
    } catch (cause) {
      set({ error: cause instanceof Error ? cause.message : "Could not read the Marketplace" });
    }
  },
}));
