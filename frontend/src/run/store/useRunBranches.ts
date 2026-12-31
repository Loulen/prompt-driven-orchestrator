import { useCallback, useEffect } from "react";
import { create } from "zustand";
import type { RunBranches } from "../../shared/generated/RunBranches";
import { keepSame } from "../../shared/lib/keepSame";
import { fetchRunBranches } from "../api/runs";
import type { WsMessage } from "../model/liveStream";
import { useLiveRefresh } from "./useLiveRefresh";

/** How often the branches are read again while the event stream is cut. */
const POLL_MS = 5_000;

interface HeldBranches {
  /** The Run on screen, and its branches once read. */
  runId: string | null;
  branches: RunBranches | null;
  /** The last reading failed. */
  failed: boolean;
}

/** The branches of a Run as a pane reads them. */
export interface BranchesRead {
  /** `null` until they are read, or while they cannot be. */
  branches: RunBranches | null;
  /** The last reading failed; `branches` is then the answer before it, if any. */
  failed: boolean;
  retry: () => void;
}

const useHeldBranches = create<HeldBranches>(() => ({ runId: null, branches: null, failed: false }));

/** Readings in the order they started, and the latest that answered. */
let started = 0;
let answered = 0;

async function read(runId: string) {
  const order = ++started;
  // The reader may leave for another Run meanwhile, and a reading started before a save may
  // answer after the one that follows it.
  const settle = (answer: (held: HeldBranches) => Partial<HeldBranches>) => {
    if (order < answered) return;
    answered = order;
    useHeldBranches.setState((held) => (held.runId === runId ? answer(held) : held));
  };
  try {
    const next = await fetchRunBranches(runId);
    settle((held) => ({ branches: keepSame(held.branches, next), failed: false }));
  } catch {
    // The last answer stays; the next event reads again.
    settle(() => ({ failed: true }));
  }
}

/** Read the branches of `runId` again, if it is on screen: a save of its pipeline changes the
 *  answer and sends no event. */
export function rereadRunBranches(runId: string) {
  if (useHeldBranches.getState().runId === runId) void read(runId);
}

const branchesHeld = (held: HeldBranches, runId: string | null | undefined) =>
  runId && held.runId === runId ? held.branches : null;

/** The branches the Run `runId` took, as read by the view that follows them. */
export function useRunBranches(runId: string | null | undefined): BranchesRead {
  const branches = useHeldBranches((held) => branchesHeld(held, runId));
  const failed = useHeldBranches((held) => !!runId && held.runId === runId && held.failed);
  const retry = useCallback(() => {
    if (!runId) return;
    // Back to the loading line while they are read again.
    useHeldBranches.setState((held) => (held.runId === runId ? { failed: false } : held));
    void read(runId);
  }, [runId]);
  return { branches, failed, retry };
}

/**
 * Follow the branches of the Run on screen: read when it opens, then on its
 * events. Called by the view that owns the Run (the canvas, the Mode Chat); the
 * panes beside it read {@link useRunBranches}.
 */
export function useFollowedRunBranches(runId: string | null | undefined): RunBranches | null {
  const load = useCallback(() => {
    if (runId) void read(runId);
  }, [runId]);
  useEffect(() => {
    useHeldBranches.setState((held) => (held.runId === (runId ?? null) ? held : { runId: runId ?? null, branches: null, failed: false }));
    load();
  }, [runId, load]);
  const concernsRun = useCallback((msg: WsMessage) => msg.type === "event" && msg.event?.run_id === runId, [runId]);
  useLiveRefresh(load, concernsRun, POLL_MS, !!runId);
  return useHeldBranches((held) => branchesHeld(held, runId));
}
