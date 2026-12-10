import { create } from "zustand";

/**
 * The « Set up starter pipelines » window (CORE-522): one for the app, opened
 * by Ctrl+K and by the empty Pipelines list, mounted by the app shell.
 */
export const useStarterSetup = create<{ open: boolean; setOpen: (open: boolean) => void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

/** Opens the « Set up starter pipelines » window. */
export const openStarterSetup = () => useStarterSetup.getState().setOpen(true);

/** Closes it. */
export const closeStarterSetup = () => useStarterSetup.getState().setOpen(false);
