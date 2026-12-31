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
}

const useHeldBranches = create<HeldBranches>(() => ({ runId: null, branches: null }));

async function read(runId: string) {
  try {
    const next = await fetchRunBranches(runId);
    // The reader may have left for another Run meanwhile.
    useHeldBranches.setState((held) => (held.runId === runId ? { branches: keepSame(held.branches, next) } : held));
  } catch {
    // The last answer stays; the next event reads again.
  }
}

/** The branches the Run `runId` took, as read by the view that follows them; `null` until then. */
export function useRunBranches(runId: string | null | undefined): RunBranches | null {
  return useHeldBranches((held) => (runId && held.runId === runId ? held.branches : null));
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
    useHeldBranches.setState((held) => (held.runId === (runId ?? null) ? held : { runId: runId ?? null, branches: null }));
    load();
  }, [runId, load]);
  const concernsRun = useCallback((msg: WsMessage) => msg.type === "event" && msg.event?.run_id === runId, [runId]);
  useLiveRefresh(load, concernsRun, POLL_MS, !!runId);
  return useRunBranches(runId);
}
