/**
 * The one way the page archives Runs (CORE-771): a row, its menu, « Stop and
 * archive », and any gesture that takes several Runs. From the click, the row
 * of every Run that leaves waits (dimmed, a spinner for its status,
 * « archiving ») until the daemon's event moves it to Archived. A failure or a
 * refusal gives the rows back. What came out of it is said by
 * `archiveOutcome.ts`, once per gesture.
 */
import { useEffect } from "react";
import { create } from "zustand";
import { runBulk } from "../../../lib/bulk";
import { cleanupRun } from "../../api/commands";
import type { ArchiveRoot } from "../../model/archiveRoots";
import { workNotRetainedOf } from "../../model/retainedWork";
import { dropReviews, sayArchiveOutcome, type ArchiveOutcome } from "./archiveOutcome";

interface ArchivingState {
  /** The Runs whose row waits, and whether their gesture was made with the keyboard. */
  waiting: ReadonlyMap<string, { byKeyboard: boolean }>;
}

const useArchivingStore = create<ArchivingState>(() => ({ waiting: new Map() }));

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

/**
 * Archive `roots` (`archiveRoots`), one request each, one after the other. A
 * Run that already waits is not sent again. `force` loses the work the daemon
 * refused to lose. Never rejects: the outcome is said on screen, then handed
 * back.
 */
export async function archiveRuns(
  roots: readonly ArchiveRoot[],
  { force = false, byKeyboard = false }: { force?: boolean; byKeyboard?: boolean } = {},
): Promise<ArchiveOutcome> {
  const { waiting } = useArchivingStore.getState();
  const taken = roots
    .filter((root) => !waiting.has(root.id))
    // A child already on its way out is said by its own gesture.
    .map((root) => ({ ...root, family: root.family.filter((id) => !waiting.has(id)) }));
  if (taken.length === 0) return { archived: [], refused: [], failed: [] };
  useArchivingStore.setState((s) => {
    const next = new Map(s.waiting);
    for (const id of taken.flatMap((root) => root.family)) next.set(id, { byKeyboard });
    return { waiting: next };
  });
  dropReviews(taken.map((root) => root.id));

  const familyOf = new Map(taken.map((root) => [root.id, root.family]));
  const settled = await runBulk(
    taken.map(({ id, label }) => ({ id, label })),
    async (id) => {
      try {
        await cleanupRun(id, { force, saidByCaller: true });
      } catch (error) {
        giveBack(familyOf.get(id) ?? [id]);
        throw error;
      }
    },
  );
  const refused = settled.failed.filter((item) => workNotRetainedOf(item.cause) !== null);
  const outcome: ArchiveOutcome = {
    archived: settled.succeeded.flatMap((item) => familyOf.get(item.id) ?? [item.id]),
    refused,
    failed: settled.failed.filter((item) => !refused.includes(item)),
  };
  sayArchiveOutcome(outcome);
  return outcome;
}

/** Forget every wait (tests). */
export function resetArchiving(): void {
  useArchivingStore.setState({ waiting: new Map() });
}
