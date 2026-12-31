/**
 * The one way the page archives Runs (CORE-771): a row, its menu, « Stop and
 * archive », and any gesture that takes several Runs. From the click, the row
 * of every Run that leaves waits (dimmed, a spinner for its status,
 * « archiving ») until the daemon's event moves it to Archived. The Runs taken
 * leave the selection; a failure or a refusal gives the rows back, ticked as
 * they were. The whole gesture is one operation of the status bar. What came
 * out of it is said by `archiveOutcome.ts`, once per gesture.
 */
import { useEffect } from "react";
import { create } from "zustand";
import { runBulk } from "../../../lib/bulk";
import { beginOperation } from "../../../shared/http/operations";
import { useSelectionStore } from "../../../stores/selectionStore";
import { cleanupRun } from "../../api/commands";
import type { ArchiveRoot } from "../../model/archiveRoots";
import { workNotRetainedOf } from "../../model/retainedWork";
import { dropReviews, sayArchiveOutcome, type ArchiveOutcome } from "./archiveOutcome";
import { archivedSinceLoad } from "./archivedSinceLoad";

/** How far a batch is, in Runs, children included: « 2/6 ». */
export interface BatchProgress {
  done: number;
  total: number;
}

/** What the control of a batch says meanwhile: « Archiving 2 of 6 runs ». */
export function batchLabel({ done, total }: BatchProgress): string {
  return `Archiving ${done} of ${total} run${total === 1 ? "" : "s"}`;
}

interface ArchivingState {
  /** The Runs whose row waits, and whether their gesture was made with the keyboard. */
  waiting: ReadonlyMap<string, { byKeyboard: boolean }>;
  /** The batches under way, by the control that counts them. */
  batches: ReadonlyMap<string, BatchProgress>;
}

const useArchivingStore = create<ArchivingState>(() => ({ waiting: new Map(), batches: new Map() }));

function setBatch(key: string | undefined, progress: BatchProgress | null) {
  if (key === undefined) return;
  useArchivingStore.setState((s) => {
    const batches = new Map(s.batches);
    if (progress) batches.set(key, progress);
    else batches.delete(key);
    return { batches };
  });
}

/** The batch the control `key` started and that is not over, or `undefined`. */
export function useArchiveBatch(key: string): BatchProgress | undefined {
  return useArchivingStore((s) => s.batches.get(key));
}

/** The Runs whose row waits on its archive. */
export function useArchivingRuns(): { has(runId: string): boolean } {
  return useArchivingStore((s) => s.waiting);
}

function giveBack(ids: readonly string[]) {
  useArchivingStore.setState((s) => {
    const waiting = new Map(s.waiting);
    for (const id of ids) waiting.delete(id);
    return { waiting };
  });
}

/** The wait of the row of `runId`, or `undefined`: how its gesture was made. */
export function archivingOf(runId: string): { byKeyboard: boolean } | undefined {
  return useArchivingStore.getState().waiting.get(runId);
}

/**
 * Whether the row of `runId` waits on its archive: under way and not yet
 * drawn archived. Once the daemon's event makes it archived, the wait ends.
 */
export function useRowArchiving(runId: string, isArchived: boolean): boolean {
  const marked = useArchivingStore((s) => s.waiting.has(runId));
  useEffect(() => {
    if (isArchived && marked) giveBack([runId]);
  }, [isArchived, marked, runId]);
  return marked && !isArchived;
}

export interface ArchiveOptions {
  /** Lose the work the daemon refused to lose. */
  force?: boolean;
  byKeyboard?: boolean;
  /** The control that counts this archive (`useArchiveBatch`): one at a time. */
  batch?: string;
}

/**
 * Archive `roots` (`archiveRoots`), one request each, one after the other: what
 * it takes is fixed here, whatever the selection becomes. A Run that already
 * waits is not sent again, nor one archived elsewhere before its turn. Never
 * rejects: the outcome is said on screen, then handed back.
 */
export async function archiveRuns(
  roots: readonly ArchiveRoot[],
  { force = false, byKeyboard = false, batch }: ArchiveOptions = {},
): Promise<ArchiveOutcome> {
  const { waiting, batches } = useArchivingStore.getState();
  const taken = roots
    .filter((root) => !waiting.has(root.id))
    // A child already on its way out is said by its own gesture.
    .map((root) => ({ ...root, family: root.family.filter((id) => !waiting.has(id)) }));
  if (taken.length === 0 || (batch !== undefined && batches.has(batch))) return { archived: [], refused: [], failed: [] };
  const leaving = taken.flatMap((root) => root.family);
  useArchivingStore.setState((s) => {
    const next = new Map(s.waiting);
    for (const id of leaving) next.set(id, { byKeyboard });
    return { waiting: next };
  });
  setBatch(batch, { done: 0, total: leaving.length });
  const ticked = new Set(useSelectionStore.getState().runs);
  useSelectionStore.getState().deselect("runs", leaving);
  dropReviews(taken.map((root) => root.id));
  const endOperation = beginOperation(leaving.length === 1 ? "Archiving run" : `Archiving ${leaving.length} runs`);

  const familyOf = new Map(taken.map((root) => [root.id, root.family]));
  const archivedElsewhere = (id: string) => archivedSinceLoad().includes(id);
  let done = 0;
  const settled = await runBulk(
    taken.map(({ id, label }) => ({ id, label })),
    async (id) => {
      const family = familyOf.get(id) ?? [id];
      try {
        if (!archivedElsewhere(id)) await cleanupRun(id, { force });
      } catch (error) {
        if (archivedElsewhere(id)) return;
        giveBack(family);
        useSelectionStore.getState().selectMore("runs", family.filter((member) => ticked.has(member)));
        throw error;
      } finally {
        done += family.length;
        setBatch(batch, { done, total: leaving.length });
      }
    },
  );
  const refused = settled.failed.filter((item) => workNotRetainedOf(item.cause) !== null);
  const outcome: ArchiveOutcome = {
    archived: settled.succeeded.flatMap((item) => familyOf.get(item.id) ?? [item.id]),
    refused,
    failed: settled.failed.filter((item) => !refused.includes(item)),
  };
  setBatch(batch, null);
  // Its outcome is said below.
  endOperation(undefined, true);
  sayArchiveOutcome(outcome);
  return outcome;
}

/** Forget every wait and every batch (tests). */
export function resetArchiving(): void {
  useArchivingStore.setState({ waiting: new Map(), batches: new Map() });
}
