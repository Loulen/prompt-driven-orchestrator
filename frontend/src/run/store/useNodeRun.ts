import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { killNode, restartNode } from "../api/commands";
import { markNodeDone, releaseNodeCompletion } from "../api/completion";
import type { MarkNodeDoneOutcome, ReleaseNodeCompletionOutcome } from "../api/completion";
import { fetchNodeIO, startNode, stopNode } from "../api/nodes";
import type { PortIO } from "../api/nodes";
import type { NodeState } from "../../shared/generated/NodeState";
import type { NodeStatus } from "../../shared/generated/NodeStatus";
import type { WsMessage } from "../model/liveStream";
import type { GestureConfirmation } from "../model/nodeGestureConfirmation";
import { completionRejected, iterationStatusOnShow } from "../model/nodeStatus";
import type { RetriedItem } from "../model/retryItem";
import { interruptedItem, shownItem } from "../model/retryItem";
import { relaunchNode } from "./relaunchNode";
import { useReopen } from "./useReopen";
import { useNodePrompt } from "./useNodePrompt";
import { retryConfirmation } from "./retryConfirmation";
import { useLiveRefresh } from "./useLiveRefresh";
import { useDaemonStreamStatus } from "./useDaemonSocket";
import { toastRefusal } from "../../shared/authorization/refusal";
import { callError, type CallError } from "./callError";

/** How often the I/O of a working node is re-read for its live artifacts. */
const LIVE_ARTIFACTS_POLL_MS = 2000;

function pollInterval(status: NodeStatus): number | null {
  switch (status) {
    case "running":
    case "awaiting_user":
    case "stale":
      return 1000;
    // #598 / ADR-0049: an interrupted node is settled but recoverable — poll it
    // at the slow terminal cadence (like the other terminal states) so the UI
    // updates when a human reopens/retries it.
    case "completed":
    case "skipped":
    case "failed":
    case "stopped":
    case "interrupted":
      return 5000;
    // Not started yet: `waiting` is admission-throttled (session cap).
    case "pending":
    case "waiting":
      return null;
  }
}

/**
 * What the last Approve click produced (#490, ADR-0035).
 *
 * `pending` exists so the verdict region always has a tenant: the handler no longer
 * clears before awaiting, so there is no window in which a previous verdict has been
 * erased and no new one written. `error` is the transport breakdown, which the
 * pre-#490 code swallowed into `console.error` and rendered as nothing.
 */
export type MarkVerdict =
  | { kind: "pending" }
  | MarkNodeDoneOutcome
  | CallError;

export type ReleaseVerdict =
  | { kind: "pending" }
  | Extract<ReleaseNodeCompletionOutcome, { kind: "refused" }>
  | CallError;


/**
 * What the last Retry/Play or Start click produced when it was REFUSED (#487
 * §"Sans le volet frontend, le correctif est invisible").
 *
 * Both handlers used to swallow their error in an empty `catch {}`: the daemon's
 * `409` — "resume the run first" for a terminal Run, "session cap reached" for a
 * force-spawn — arrived and rendered as nothing, so the operator clicked and saw no
 * change at all. This is the verdict the panel now renders at the gesture, exactly
 * as `markVerdict` does for Approve (#490). Success needs no tenant here (the
 * node flips to `running` and the terminal re-shows), so `null` is the resting
 * state; only a refusal writes one.
 */
export type ActionVerdict = {
  action: "retry" | "reopen" | "start" | "restart";
  message: string;
};

export interface UseNodeRunOptions {
  isArchived?: boolean;
  /** Read the prompt too (default); the Mode Chat shows none, so asks for none. */
  withPrompt?: boolean;
  /** The node's name, said in the Retry's confirmation; its id when absent. */
  nodeName?: string | null;
  /** The node runs once per item of a list: a Retry replays one (`runsPerItem`). */
  perItem?: boolean;
  /** A `script` node: no conversation to take up, its Reopen is a Retry. */
  isScript?: boolean;
  /**
   * Fired once a retry has actually been sent (#346 seam). The terminal inset's
   * display mode stays presentational state in `NodeDetailPanel`, but a retry
   * revives the session and must re-show the terminal beside the details — so
   * the flip travels back out as a callback instead of dragging `terminalView`
   * into this hook. NOT called on the confirm-dialog path, where nothing has
   * been retried yet. `item`: the one a Retry replays, absent on a node that does
   * not run once per item.
   */
  onRetryStarted?: (item?: number) => void;
}

/**
 * Run-command orchestration for one node of one run: the per-iter prompt and IO
 * reads, plus every command the node detail panel can send (stop / retry /
 * start / mark complete, and the two stale-banner actions).
 *
 * `selectedIter` is an **argument, not state**. It is both an orchestration
 * input (every read and `mark_node_done` is iter-scoped) and the IterSelector's
 * UI state; the panel owns the selector (`useSelectedIter`, which falls back to
 * `node.iter` when the selection belongs to another node) and passes the
 * resolved iter down, so there is exactly one owner and no second copy to keep
 * in sync.
 *
 * The archive guard gates the **prompt fetch only** (#315): the IO effect never
 * looks at `isArchived`, so an archived node still reports its preserved
 * artifacts — one-shot for a pending one, on the `pollInterval` cadence
 * otherwise.
 */
export function useNodeRun(
  runId: string,
  node: NodeState,
  selectedIter: number,
  { isArchived, withPrompt = true, nodeName, perItem = false, isScript = false, onRetryStarted }: UseNodeRunOptions,
) {
  const prompt = useNodePrompt(runId, node, selectedIter, isArchived || !withPrompt);
  const [inputs, setInputs] = useState<PortIO[]>([]);
  const [outputs, setOutputs] = useState<PortIO[]>([]);
  // The iteration `outputs` were read for: until it is the one on screen, the
  // outputs are not known (Approve waits rather than guess, CORE-211).
  const [outputsIter, setOutputsIter] = useState<number | null>(null);
  // ADR-0089: the iteration's live artifacts, polled with the I/O.
  const [live, setLive] = useState<LiveArtifactIO[]>([]);
  // #490: a VERDICT object, not `string[] | null`. The old shape was
  // *structurally incapable* of expressing "refused for a reason that has no port
  // list" — which is the bug: the transition guard's refusal ("resume the run
  // first") arrived with an empty list and the banner was gated on `length > 0`, so
  // the most frequent refusal of all rendered nothing.
  //
  // Scoped by `iter` on the `useSelectedIter` idiom of the detail panel, which also
  // kills a latent second bug: a verdict from iter 3 surviving a switch back to iter 1.
  const [markVerdict, setMarkVerdict] = useState<
    ({ iter: number } & MarkVerdict) | null
  >(null);
  const [releaseVerdict, setReleaseVerdict] = useState<
    ({ iter: number } & ReleaseVerdict) | null
  >(null);
  // CORE-206: the confirmation a Retry asks (live session, downstream reset), until answered.
  const [pendingRetry, setPendingRetry] = useState<{ confirmation: GestureConfirmation; iter?: number } | null>(null);
  // #487: the refusal of the last Retry/Play or Start click, rendered at the
  // gesture. `null` while nothing was refused.
  const [actionVerdict, setActionVerdict] = useState<ActionVerdict | null>(null);

  const interval = pollInterval(node.status);
  const reloadIORef = useRef<() => void>(() => {});
  const isStaleIter = selectedIter !== node.iter;
  // An item replayed behind the last one changes while the node's status does not.
  const shownStatus = iterationStatusOnShow(node, selectedIter);

  useEffect(() => {
    const oneShot = isStaleIter || (interval === null && (node.status === "pending" || node.status === "waiting"));

    if (oneShot) {
      let cancelled = false;
      fetchNodeIO(runId, node.node_id, selectedIter)
        .then((io) => {
          if (!cancelled) {
            setInputs(io.inputs);
            setOutputs(io.outputs);
            setOutputsIter(selectedIter);
            setLive(io.live ?? []);
          }
        })
        .catch(() => {});
      return () => {
        cancelled = true;
      };
    }

    if (interval === null) return;

    let cancelled = false;

    async function pollIO() {
      try {
        const io = await fetchNodeIO(runId, node.node_id, selectedIter);
        if (!cancelled) {
          setInputs(io.inputs);
          setOutputs(io.outputs);
          setOutputsIter(selectedIter);
          setLive(io.live ?? []);
        }
      } catch {
        // ignore
      }
    }

    pollIO();
    reloadIORef.current = () => void pollIO();
    return () => {
      cancelled = true;
      reloadIORef.current = () => {};
    };
  }, [interval, node.node_id, selectedIter, runId, isStaleIter, node.status, shownStatus]);

  // ADR-0084: the I/O follow the Run's events while the event stream is open
  // (a slow safety net aside), and the `pollInterval` cadence only while it is
  // not.
  const reloadIO = useCallback(() => reloadIORef.current(), []);
  const concernsRun = useCallback(
    (msg: WsMessage) => msg.type === "event" && msg.event?.run_id === runId,
    [runId],
  );
  useLiveRefresh(reloadIO, concernsRun, interval, interval !== null && !isStaleIter);
  // ADR-0089: writing a live artifact emits no Run event, so while the node
  // works and the stream is open (which stops the poll above), its I/O is
  // still re-read every few seconds.
  const streamOpen = useDaemonStreamStatus() === "connected";
  const works = node.status === "running" || node.status === "awaiting_user";
  useEffect(() => {
    if (!works || isStaleIter || !streamOpen) return;
    const timer = setInterval(() => reloadIORef.current(), LIVE_ARTIFACTS_POLL_MS);
    return () => clearInterval(timer);
  }, [works, isStaleIter, streamOpen]);

  const stop = useCallback(async () => {
    try {
      await stopNode(runId, node.node_id);
    } catch (e) {
      // best-effort; a refusal of the caller's rights is said (CORE-42)
      toastRefusal(e);
    }
  }, [runId, node.node_id]);

  // #487: a fresh attempt clears the previous refusal, then either writes a new
  // one or resolves silently. The daemon's `409` ("resume the run first") is no
  // longer swallowed — it becomes the rendered verdict.
  const refuse = useCallback((action: ActionVerdict["action"], e: unknown) => {
    setActionVerdict({ action, message: e instanceof Error ? e.message : String(e) });
  }, []);
  const refuseRetry = useCallback((e: unknown) => refuse("retry", e), [refuse]);

  const sendRetry = useCallback(async (iter?: number) => {
    setActionVerdict(null);
    try {
      await relaunchNode(runId, node.node_id, iter);
      // Session revives (status → running once refreshRun lands the NodeStarted
      // event); re-show the terminal beside the details rather than full-frame.
      onRetryStarted?.(iter);
    } catch (e) {
      refuseRetry(e);
    }
  }, [runId, node.node_id, onRetryStarted, refuseRetry]);

  // CORE-206: a Retry that ends a live session or resets downstream nodes asks
  // first; otherwise it goes at once.
  const askRetry = useCallback(async ({ iter, status }: RetriedItem) => {
    setActionVerdict(null);
    let confirmation: GestureConfirmation | null;
    try {
      confirmation = await retryConfirmation({
        runId,
        nodeId: node.node_id,
        iter,
        status,
        nodeName: nodeName || node.node_id,
        failureReason: node.failure_reason,
      });
    } catch (e) {
      refuseRetry(e);
      return;
    }
    // Not retried yet → leave terminalView untouched.
    if (confirmation) setPendingRetry({ confirmation, iter });
    else await sendRetry(iter);
  }, [runId, node.node_id, node.failure_reason, nodeName, sendRetry, refuseRetry]);

  // CORE-644: on a node run once per item, the item on screen; from the
  // interrupted banner, the one that is interrupted, which it reopens.
  const retry = useCallback(() => askRetry(shownItem(node, perItem, selectedIter)), [askRetry, node, perItem, selectedIter]);
  const dead = useMemo(() => interruptedItem(node, perItem, selectedIter), [node, perItem, selectedIter]);
  const reopen = useReopen(runId, node, dead, isScript, {
    askRetry,
    onStart: useCallback(() => setActionVerdict(null), []),
    onRefused: useCallback((e: unknown) => refuse("reopen", e), [refuse]),
    onStarted: onRetryStarted,
  });

  // The item asked for, even if another one is on screen by now.
  const confirmRetry = useCallback(async () => {
    setPendingRetry(null);
    await sendRetry(pendingRetry?.iter);
  }, [sendRetry, pendingRetry]);

  const cancelRetry = useCallback(() => {
    setPendingRetry(null);
  }, []);

  // #204: force-spawn a pending node out of dependency order. The daemon owns
  // the run-status gate (a non-spawnable run returns 409). #487: that 409 —
  // swallowed before, so a click on a pending node in a terminal run looked like
  // it did nothing — is now surfaced as a rendered verdict, like Retry.
  const start = useCallback(async () => {
    setActionVerdict(null);
    try {
      await startNode(runId, node.node_id);
    } catch (e) {
      refuse("start", e);
    }
  }, [runId, node.node_id, refuse]);

  const markComplete = useCallback(async () => {
    // #490: NO `setMarkVerdict(null)` preamble. Clearing before awaiting is what
    // made the banner flicker — on a lying `200` nothing was written back, so a
    // verdict from a previous click vanished and never returned. The region always
    // has a tenant: `pending` occupies it, and every exit writes a verdict.
    const iter = selectedIter;
    setMarkVerdict({ iter, kind: "pending" });
    try {
      const outcome: MarkNodeDoneOutcome = await markNodeDone(runId, node.node_id, iter);
      setMarkVerdict({ iter, ...outcome });
    } catch (e) {
      // No longer swallowed into `console.error`: a POST that never lands must not
      // look like a success.
      setMarkVerdict({ iter, ...callError(e) });
    }
  }, [runId, node.node_id, selectedIter]);

  // CORE-723: a Reopen runs a stopped or interrupted node again on the same
  // iteration; why its Approve was refused meanwhile is then over. An interrupted
  // node completes too: what its Approve gave otherwise (it failed) stays.
  useEffect(() => {
    if (node.status === "stopped") return () => setMarkVerdict(null);
    if (node.status === "interrupted") return () => setMarkVerdict((v) => (v && completionRejected(v) ? null : v));
  }, [node.status]);

  const releaseCompletion = useCallback(async () => {
    const iter = selectedIter;
    setReleaseVerdict({ iter, kind: "pending" });
    try {
      const outcome = await releaseNodeCompletion(runId, node.node_id, iter);
      setReleaseVerdict(
        outcome.kind === "released" ? null : { iter, ...outcome },
      );
    } catch (e) {
      setReleaseVerdict({ iter, ...callError(e) });
    }
  }, [runId, node.node_id, selectedIter]);

  // The two stale-banner actions (ADR-0032 §1: historical runs only). Iter-scoped
  // like the reads — the banner acts on the iteration on screen, not on
  // `node.iter`.
  const killStale = useCallback(async () => {
    try {
      await killNode(runId, node.node_id, selectedIter);
    } catch (e) {
      toastRefusal(e); // best-effort; a refusal is said
    }
  }, [runId, node.node_id, selectedIter]);

  const restartIteration = useCallback(async () => {
    setActionVerdict(null);
    try {
      await restartNode(runId, node.node_id, selectedIter);
      onRetryStarted?.();
    } catch (e) {
      refuse("restart", e);
    }
  }, [runId, node.node_id, selectedIter, onRetryStarted, refuse]);

  return {
    prompt,
    inputs,
    outputs,
    outputsIter,
    live,
    markVerdict,
    releaseVerdict,
    actionVerdict,
    retryConfirm: pendingRetry?.confirmation ?? null,
    stop,
    retry,
    reopen,
    confirmRetry,
    cancelRetry,
    start,
    markComplete,
    releaseCompletion,
    killStale,
    restartIteration,
  };
}
