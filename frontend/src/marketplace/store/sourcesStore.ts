import { create } from "zustand";
import type { SourceView } from "../../shared/generated/SourceView";
import { fetchSources } from "../api/sources";
import { useMarketplaceStore } from "./marketplaceStore";

interface SourcesState {
  sources: SourceView[] | null;
  error: string | null;
  reload: () => Promise<void>;
  /** A gesture changed the Sources: they and the Marketplace read again. */
  changed: () => Promise<void>;
}

/** The Sources d'extensions, shared by Settings › Sources and the Marketplace's drawer. */
export const useSourcesStore = create<SourcesState>((set, get) => ({
  sources: null,
  error: null,
  reload: async () => {
    try {
      set({ sources: await fetchSources(), error: null });
    } catch (cause) {
      set({ error: cause instanceof Error ? cause.message : "Could not read the Sources" });
    }
  },
  changed: async () => {
    await Promise.all([get().reload(), useMarketplaceStore.getState().reload()]);
  },
}));
