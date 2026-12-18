/**
 * The Runs the event stream announced archived since this page loaded
 * (`run_archived`). The list leaves an archived Run out for the section
 * Archived, paged apart and only read open (CORE-377): this record is how the
 * page still knows a Run it was showing is now archived, the section folded
 * (CORE-434).
 */
import { create } from "zustand";

interface ArchivedSinceLoad {
  ids: ReadonlySet<string>;
}

const useArchivedStore = create<ArchivedSinceLoad>(() => ({ ids: new Set<string>() }));

/** The daemon announced `runId` archived. */
export function noteArchived(runId: string): void {
  if (useArchivedStore.getState().ids.has(runId)) return;
  useArchivedStore.setState((s) => ({ ids: new Set(s.ids).add(runId) }));
}

/** Whether the daemon announced `runId` archived since the page loaded. */
export function useArchivedSinceLoad(runId: string): boolean {
  return useArchivedStore((s) => s.ids.has(runId));
}

/** The ids announced archived so far. */
export function archivedSinceLoad(): string[] {
  return [...useArchivedStore.getState().ids];
}

/** Forget every announcement (tests). */
export function resetArchivedSinceLoad(): void {
  useArchivedStore.setState({ ids: new Set<string>() });
}
