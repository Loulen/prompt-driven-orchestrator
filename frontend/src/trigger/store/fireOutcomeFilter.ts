/**
 * The « Outcome » filter of a Trigger's fire history (CONTEXT.md → *Filtre
 * d'outcome*): one value for every Trigger, kept in this browser's
 * `localStorage`. An unreadable or unknown stored value is no filter. A choice
 * made in another tab arrives through the `storage` event.
 */
import { useSyncExternalStore } from "react";
import { normalizeOutcomeFilter, type FireOutcome } from "../model/outcome";

export const FIRE_OUTCOME_FILTER_STORAGE_KEY = "pdo.ui.triggerFireOutcomes";

const NONE: FireOutcome[] = [];
const listeners = new Set<() => void>();
// The snapshot of the last raw value read, so React sees a stable array.
let cached: { raw: string | null; value: FireOutcome[] } = { raw: null, value: NONE };
// The choice a refused write (quota, storage disabled) could not keep: it
// still holds for this page's life.
let unkept: FireOutcome[] | null = null;

function readRaw(): string | null {
  try {
    return localStorage.getItem(FIRE_OUTCOME_FILTER_STORAGE_KEY);
  } catch {
    return null;
  }
}

function parse(raw: string | null): FireOutcome[] {
  if (raw == null) return NONE;
  try {
    return normalizeOutcomeFilter(JSON.parse(raw));
  } catch {
    return NONE;
  }
}

/** The stored filter; none chosen (or unreadable) is every outcome. */
export function loadFireOutcomeFilter(): FireOutcome[] {
  if (unkept) return unkept;
  const raw = readRaw();
  if (raw !== cached.raw) cached = { raw, value: parse(raw) };
  return cached.value;
}

/** Keep `outcomes` as the filter, in the menu's order; none clears it. */
export function saveFireOutcomeFilter(outcomes: readonly string[]): void {
  const value = normalizeOutcomeFilter(outcomes);
  try {
    if (value.length === 0) localStorage.removeItem(FIRE_OUTCOME_FILTER_STORAGE_KEY);
    else localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, JSON.stringify(value));
    unkept = null;
  } catch {
    // quota / disabled / private mode: the choice holds in memory, not kept
    unkept = value;
  }
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || e.key === FIRE_OUTCOME_FILTER_STORAGE_KEY) listener();
  };
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

/** The filter and its setter, shared by every fire history of this browser. */
export function useFireOutcomeFilter(): [FireOutcome[], (outcomes: readonly string[]) => void] {
  const outcomes = useSyncExternalStore(subscribe, loadFireOutcomeFilter, loadFireOutcomeFilter);
  return [outcomes, saveFireOutcomeFilter];
}
