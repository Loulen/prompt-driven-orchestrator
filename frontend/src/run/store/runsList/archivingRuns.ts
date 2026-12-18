/**
 * The Runs whose archive is under way: their confirmation closed at once
 * (`closeOnConfirm`), their row waits (dimmed, a spinner for its status,
 * « archiving ») until the daemon's event moves it to Archived. A failure
 * gives the row back; the failure itself is the operation's toast.
 */
import { useEffect } from "react";
import { create } from "zustand";
import { cleanupRun } from "../../api/commands";

interface ArchivingState {
  ids: ReadonlySet<string>;
}

export const useArchivingStore = create<ArchivingState>(() => ({ ids: new Set<string>() }));

function mark(runId: string, on: boolean) {
  useArchivingStore.setState((s) => {
    const ids = new Set(s.ids);
    if (on) ids.add(runId);
    else ids.delete(runId);
    return { ids };
  });
}

/**
 * Whether the row of `runId` waits on its archive: under way and not yet
 * drawn archived. Once the daemon's event makes it archived, the wait ends.
 */
export function useRowArchiving(runId: string, isArchived: boolean): boolean {
  const marked = useArchivingStore((s) => s.ids.has(runId));
  useEffect(() => {
    if (isArchived && marked) archiveSettled(runId);
  }, [isArchived, marked, runId]);
  return marked && !isArchived;
}

/**
 * Archive `runId`, its row waiting meanwhile. The request is an Opération en
 * cours (the status bar counts it, its failure is toasted with the daemon's
 * message). A success leaves the row waiting until the daemon's event makes it
 * archived — its mark is then cleared when the row is drawn archived — a
 * failure gives it back. `force` archives a work not retained anyway. Hands
 * back the request's promise, its rejection included.
 */
export function archiveRun(runId: string, opts: { force?: boolean } = {}): Promise<void> {
  mark(runId, true);
  return cleanupRun(runId, opts).then(
    () => undefined,
    (error: unknown) => {
      mark(runId, false);
      throw error;
    },
  );
}

/** The row of `runId` is drawn archived: its wait is over. */
export function archiveSettled(runId: string): void {
  if (useArchivingStore.getState().ids.has(runId)) mark(runId, false);
}

/** Forget every wait (tests). */
export function resetArchiving(): void {
  useArchivingStore.setState({ ids: new Set<string>() });
}
