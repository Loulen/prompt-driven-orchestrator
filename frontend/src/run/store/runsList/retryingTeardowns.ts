/**
 * CORE-586: the Runs whose teardown a person asked to retry (« Retry
 * archive cleanup » on the row, « Retry » in the Info tab). They wait,
 * « Retrying… », until the daemon's event says how it ended: nothing left on
 * the disk (`run_teardown_done`: the toast says what was reclaimed), or the
 * archive still incomplete (`run_archive_incomplete`: the banner updates).
 * A refused request gives them back; the refusal is the operation's toast.
 */
import { create } from "zustand";
import { retryTeardown } from "../../api/commands";
import { toast } from "../../../shared/ui/kit";
import { reclaimedToast } from "../../model/archiveIncomplete";

interface RetryingState {
  /** By Run: the bytes its archive left on the disk when the Retry was asked. */
  runs: ReadonlyMap<string, number | undefined>;
}

export const useRetryingStore = create<RetryingState>(() => ({ runs: new Map() }));

function set(runId: string, bytes: number | undefined, on: boolean) {
  useRetryingStore.setState((s) => {
    const runs = new Map(s.runs);
    if (on) runs.set(runId, bytes);
    else runs.delete(runId);
    return { runs };
  });
}

/** Whether the teardown of `runId` is being retried from here. */
export function useRetryingTeardown(runId: string): boolean {
  return useRetryingStore((s) => s.runs.has(runId));
}

/** Retry the teardown of `runId`, whose archive left `bytesLeft` on the disk. */
export function retryArchiveCleanup(runId: string, bytesLeft: number | undefined): Promise<void> {
  set(runId, bytesLeft, true);
  return retryTeardown(runId).catch((error: unknown) => {
    set(runId, undefined, false);
    throw error;
  });
}

/**
 * The daemon's event on the teardown of `runId`: `done` (nothing left on the
 * disk) or not. A Retry asked from here ends; a success says what it reclaimed.
 */
export function teardownSettled(runId: string, done: boolean): void {
  const { runs } = useRetryingStore.getState();
  if (!runs.has(runId)) return;
  const bytes = runs.get(runId);
  set(runId, undefined, false);
  if (done) toast(reclaimedToast(bytes), "success");
}

/** Forget every Retry (tests). */
export function resetRetrying(): void {
  useRetryingStore.setState({ runs: new Map() });
}
