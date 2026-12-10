import { useCallback, useSyncExternalStore } from "react";
import {
  PAGE_MODE_STORAGE_KEY,
  loadPageModePreference,
  pageModeFor,
  savePageModePreference,
  type PageMode,
} from "../lib/pageMode";
import { cssViewport } from "../shared/ui/zoom";

// The choice of this session, for a store that cannot keep it.
let sessionChoice: PageMode | null = null;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());

/** Forgets the choice of this session (tests). */
export function resetPageMode(): void {
  sessionChoice = null;
  emit();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || e.key === PAGE_MODE_STORAGE_KEY) listener();
  };
  window.addEventListener("storage", onStorage);
  window.addEventListener("resize", listener);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
    window.removeEventListener("resize", listener);
  };
}

/** A string snapshot: React re-renders only when the mode really changes. */
const snapshot = () => pageModeFor(loadPageModePreference() ?? sessionChoice, cssViewport().width);

/**
 * The mode of the Run's page (CONTEXT.md « Mode Chat »): the choice of this
 * device, else Chat on a narrow screen and Canvas on a wide one. `setMode`
 * keeps the choice on the device.
 */
export function usePageMode(): { mode: PageMode; setMode: (mode: PageMode) => void } {
  const mode = useSyncExternalStore(subscribe, snapshot, () => "canvas") as PageMode;
  const setMode = useCallback((next: PageMode) => {
    sessionChoice = next;
    savePageModePreference(next);
    emit();
  }, []);
  return { mode, setMode };
}
