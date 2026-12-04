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

const useArchivedSinceLoad = create<ArchivedSinceLoad>(() => ({ ids: new Set<string>() }));

/** The daemon announced `runId` archived. */
export function noteArchived(runId: string): void {
  if (useArchivedSinceLoad.getState().ids.has(runId)) return;
  useArchivedSinceLoad.setState((s) => ({ ids: new Set(s.ids).add(runId) }));
}

/** The ids announced archived so far. */
export function archivedSinceLoad(): string[] {
  return [...useArchivedSinceLoad.getState().ids];
}

/** Forget every announcement (tests). */
export function resetArchivedSinceLoad(): void {
  useArchivedSinceLoad.setState({ ids: new Set<string>() });
}
