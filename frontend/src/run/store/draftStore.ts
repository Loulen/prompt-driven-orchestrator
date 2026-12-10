import { useCallback, useSyncExternalStore } from "react";

/**
 * The **Brouillon** (CONTEXT.md, CORE-488): the text in progress in the
 * Réponse box, one per Run, kept on this device (`pdo.draft.<run>`). The
 * Mode Chat's box and the Mode Canvas's share it; it survives a change of Run
 * or of mode and the passage from a node to the next (it is the Run's, not a
 * node's). Emptied once a Réponse leaves it, kept on a refusal. Guarded like
 * every `pdo.*` preference: a full or disabled store degrades to memory.
 */

const PREFIX = "pdo.draft.";

/** The drafts in memory, the store's mirror (and its only copy when the store is off). */
const memory = new Map<string, string>();
const listeners = new Set<() => void>();

function keyOf(runId: string): string {
  return `${PREFIX}${runId}`;
}

/** The Brouillon of `runId`, empty when there is none. */
export function readDraft(runId: string): string {
  const cached = memory.get(runId);
  if (cached !== undefined) return cached;
  let stored = "";
  try {
    stored = localStorage.getItem(keyOf(runId)) ?? "";
  } catch {
    // disabled store: memory only
  }
  memory.set(runId, stored);
  return stored;
}

/** Keep `text` as the Brouillon of `runId`; an empty text forgets it. */
export function writeDraft(runId: string, text: string): void {
  if (readDraft(runId) === text) return;
  memory.set(runId, text);
  try {
    if (text === "") localStorage.removeItem(keyOf(runId));
    else localStorage.setItem(keyOf(runId), text);
  } catch {
    // quota / disabled / private mode: memory only for this session
  }
  for (const listener of listeners) listener();
}

/** Forget every draft in memory (tests). */
export function resetDrafts(): void {
  memory.clear();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  // Another tab of this browser wrote a draft: read it again.
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || e.key.startsWith(PREFIX)) {
      if (e.key) memory.delete(e.key.slice(PREFIX.length));
      else memory.clear();
      listener();
    }
  };
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

/** The Brouillon of `runId` and its setter: every box of the Run shows the same text. */
export function useDraft(runId: string): [string, (text: string | ((previous: string) => string)) => void] {
  const text = useSyncExternalStore(subscribe, () => readDraft(runId));
  const set = useCallback(
    (next: string | ((previous: string) => string)) =>
      writeDraft(runId, typeof next === "function" ? next(readDraft(runId)) : next),
    [runId],
  );
  return [text, set];
}
