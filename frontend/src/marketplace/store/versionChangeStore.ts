import { create } from "zustand";

/** The reason a change of version was refused. */
export interface VersionRefusal {
  version: string;
  reason: string;
}

interface VersionChangeState {
  /** The versions being installed right now, by listing key (the request is in flight). */
  pending: Record<string, string>;
  /** The refused changes the Administrator has not dismissed, by listing key. */
  refusals: Record<string, VersionRefusal>;
  begin: (key: string, version: string) => void;
  end: (key: string) => void;
  refuse: (key: string, refusal: VersionRefusal) => void;
  dismiss: (key: string) => void;
}

const without = <T,>(record: Record<string, T>, key: string): Record<string, T> =>
  Object.fromEntries(Object.entries(record).filter(([other]) => other !== key));

/**
 * What a change of version leaves on screen beyond the daemon's own listing:
 * the one in flight, and the refusal that stays (« Update refused ») until it
 * is dismissed. Shared by the Marketplace and Settings › Installed.
 */
export const useVersionChangeStore = create<VersionChangeState>((set) => ({
  pending: {},
  refusals: {},
  begin: (key, version) => set((s) => ({ pending: { ...s.pending, [key]: version }, refusals: without(s.refusals, key) })),
  end: (key) => set((s) => ({ pending: without(s.pending, key) })),
  refuse: (key, refusal) => set((s) => ({ refusals: { ...s.refusals, [key]: refusal } })),
  dismiss: (key) => set((s) => ({ refusals: without(s.refusals, key) })),
}));
