import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { useNodeRun } from "./useNodeRun";
import * as commandsApi from "../api/commands";
import * as completionApi from "../api/completion";
import * as nodesApi from "../api/nodes";
import type { NodeIO } from "../api/nodes";
import type { NodeState } from "../../shared/generated/NodeState";
import { ApiError } from "../../shared/http/client";

vi.mock("../api/nodes", () => ({
  fetchPrompt: vi.fn(),
  fetchNodeIO: vi.fn(),
  startNode: vi.fn(),
  stopNode: vi.fn(),
  retryNode: vi.fn(),
  retryNodePreview: vi.fn(),
}));
vi.mock("../api/completion", () => ({
  markNodeDone: vi.fn(),
  releaseNodeCompletion: vi.fn(),
}));
vi.mock("../api/commands", () => ({
  killNode: vi.fn(),
  restartNode: vi.fn(),
}));
// The tab's event stream, closed unless a test opens it.
const stream = vi.hoisted(() => ({ status: "closed" }));
vi.mock("./useDaemonSocket", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./useDaemonSocket")>()),
  useDaemonStreamStatus: () => stream.status,
}));

/** The three API modules the hook calls, as one namespace. */
const api = { ...nodesApi, ...completionApi, ...commandsApi };

const IO: NodeIO = {
  inputs: [{ port: "brief", repeated: false, files: [] }],
  outputs: [{ port: "plan", repeated: false, files: [] }],
};

function makeNode(overrides?: Partial<NodeState>): NodeState {
  return { frontmatter_retries: 0,
    node_id: "n1",
    status: "running",
    iter: 1,
    started_at: null,
    completed_at: null,
    failure_reason: null,
    iterations: [],
    ...overrides,
  };
}

// `waitFor` needs a real clock, and every cadence assertion below needs a fake
// one — so the promise queue is drained explicitly instead. Two turns: the API
// promise resolves on the first, the state write lands on the second.
async function flush() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

async function advance(ms: number) {
  await act(async () => {
    vi.advanceTimersByTime(ms);
    await Promise.resolve();
    await Promise.resolve();
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(api.fetchPrompt).mockReset().mockResolvedValue("PROMPT");
  vi.mocked(api.fetchNodeIO).mockReset().mockResolvedValue(IO);
  vi.mocked(api.markNodeDone).mockReset().mockResolvedValue({ kind: "completed" });
  vi.mocked(api.releaseNodeCompletion).mockReset().mockResolvedValue({ kind: "released" });
  vi.mocked(api.retryNodePreview)
    .mockReset()
    .mockResolvedValue({ downstream: [], affected_count: 0, with_artifacts: [], sessions_ended: [] });
  vi.mocked(api.retryNode).mockReset().mockResolvedValue({ ok: true, iter: 2, invalidated: [] });
  vi.mocked(api.stopNode).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.startNode).mockReset().mockResolvedValue({ ok: true, iter: 1 });
  vi.mocked(api.killNode).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.restartNode).mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useNodeRun — prompt fetch (#315 archive guard)", () => {
  it("fetches the prompt once for a live node", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, {}),
    );
    await flush();
    expect(api.fetchPrompt).toHaveBeenCalledTimes(1);
    expect(api.fetchPrompt).toHaveBeenCalledWith("run-1", "n1", 1);
    expect(result.current.prompt).toEqual({ text: "PROMPT", missing: false });
  });

  it("never fetches the prompt for an archived run", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "completed" }), 1, { isArchived: true }),
    );
    await flush();
    expect(api.fetchPrompt).not.toHaveBeenCalled();
    expect(result.current.prompt.text).toBeNull();
  });

  it("never fetches the prompt for a pending node, archived or not", async () => {
    renderHook(() => useNodeRun("run-1", makeNode({ status: "pending" }), 1, {}));
    await flush();
    expect(api.fetchPrompt).not.toHaveBeenCalled();
  });

  it("asks for none of a node skipped before it ran, but reads the one of a node skipped once stopped (CORE-757)", async () => {
    const [at, later] = ["2026-01-01T00:00:00Z", "2026-01-01T00:01:00Z"];
    const skipped = (completed_at: string) =>
      makeNode({
        status: "skipped",
        started_at: at,
        completed_at,
        iterations: [{ iter: 1, status: "skipped", started_at: at, completed_at }],
      });
    const { result, rerender } = renderHook(({ node }) => useNodeRun("r1", node, 1, {}), { initialProps: { node: skipped(at) } });
    await flush();
    expect(api.fetchPrompt).not.toHaveBeenCalled();
    expect(result.current.prompt.missing).toBe(true);
    rerender({ node: skipped(later) });
    await flush();
    expect(result.current.prompt.text).toBe("PROMPT");
  });

  it("does fetch the prompt of a past iteration of a pending node", async () => {
    // A pending node with a stale iter selected: the iteration on screen HAS run,
    // so its rendered prompt exists on disk.
    renderHook(() => useNodeRun("run-1", makeNode({ status: "pending", iter: 3 }), 1, {}));
    await flush();
    expect(api.fetchPrompt).toHaveBeenCalledWith("run-1", "n1", 1);
  });

  // CORE-684: the panel now stands on a lap whose launch failed.
  describe("on a lap that never started", () => {
    const START = "2026-01-01T00:00:00Z";
    const NOT_FOUND = new ApiError("prompt file not found", { status: 404 });
    const row = (iter: number, status: NodeState["status"]) =>
      ({ iter, status, started_at: `${START}#${iter}`, completed_at: null }) as NodeState["iterations"][number];
    const failedAt2 = makeNode({ status: "interrupted", iter: 2, iterations: [row(1, "completed")] });
    const runningAt2 = makeNode({ status: "running", iter: 2, iterations: [row(1, "completed"), row(2, "running")] });
    const doneAt2 = makeNode({ status: "completed", iter: 2, iterations: [row(1, "completed"), row(2, "completed")] });
    const render = (node: NodeState, iter: number) =>
      renderHook((p: { node: NodeState; iter: number }) => useNodeRun("run-1", p.node, p.iter, {}), {
        initialProps: { node, iter },
      });

    beforeEach(() => {
      vi.mocked(api.fetchPrompt).mockImplementation(async (_run, _node, iter) => `PROMPT ${iter}`);
    });

    it("has no prompt, and asks for none", async () => {
      const { result } = render(failedAt2, 2);
      await flush();
      expect(result.current.prompt).toEqual({ text: null, missing: true });
      expect(api.fetchPrompt).not.toHaveBeenCalled();
    });

    it("does not keep the prompt of the lap picked before", async () => {
      const { result, rerender } = render(failedAt2, 1);
      await flush();
      expect(result.current.prompt.text).toBe("PROMPT 1");
      rerender({ node: failedAt2, iter: 2 });
      expect(result.current.prompt.text).toBeNull();
    });

    it("shows its own prompt once it starts, even written after the start", async () => {
      const { result, rerender } = render(failedAt2, 2);
      await flush();
      vi.mocked(api.fetchPrompt).mockRejectedValueOnce(NOT_FOUND);
      rerender({ node: runningAt2, iter: 2 });
      await flush();
      expect(result.current.prompt).toEqual({ text: null, missing: false });
      await advance(2000);
      expect(result.current.prompt.text).toBe("PROMPT 2");
    });

    it("reads the prompt of a lap that ended before it could be read", async () => {
      vi.mocked(api.fetchPrompt).mockRejectedValueOnce(NOT_FOUND);
      const { result, rerender } = render(runningAt2, 2);
      await flush();
      rerender({ node: doneAt2, iter: 2 });
      await flush();
      expect(result.current.prompt.text).toBe("PROMPT 2");
    });
  });

  it("says a settled lap without a prompt file has none, but not on another error", async () => {
    vi.mocked(api.fetchPrompt).mockRejectedValue(new ApiError("prompt file not found", { status: 404 }));
    const gone = renderHook(() => useNodeRun("run-1", makeNode({ status: "skipped" }), 1, {}));
    await flush();
    expect(gone.result.current.prompt.missing).toBe(true);
    vi.mocked(api.fetchPrompt).mockRejectedValue(new TypeError("network down"));
    const down = renderHook(() => useNodeRun("run-1", makeNode({ status: "completed" }), 1, {}));
    await flush();
    expect(down.result.current.prompt.missing).toBe(false);
  });
});

describe("useNodeRun — IO reads", () => {
  it("emits exactly ONE IO fetch and never polls for an archived pending node", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "pending" }), 1, { isArchived: true }),
    );
    await flush();
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
    expect(result.current.inputs).toEqual(IO.inputs);
    expect(result.current.outputs).toEqual(IO.outputs);

    await advance(60_000);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
  });

  it("reads the IO of an archived non-pending node on the settled cadence (the guard is prompt-only)", async () => {
    renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "completed" }), 1, { isArchived: true }),
    );
    await flush();
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
    await advance(5000);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(2);
  });

  it("polls IO every 1000ms for a running node", async () => {
    renderHook(() => useNodeRun("run-1", makeNode({ status: "running" }), 1, {}));
    await flush();
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);

    await advance(999);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
    await advance(1);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(2);
    await advance(2000);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(4);
  });

  it("re-reads a working node's IO every 2 s while the stream is open, for its live artifacts (ADR-0089)", async () => {
    stream.status = "connected";
    try {
      renderHook(() => useNodeRun("run-1", makeNode({ status: "running" }), 1, {}));
      await flush();
      expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
      await advance(1999);
      expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
      await advance(1);
      expect(api.fetchNodeIO).toHaveBeenCalledTimes(2);
    } finally {
      stream.status = "closed";
    }
  });

  it("polls IO every 1000ms for awaiting_user and stale too", async () => {
    for (const status of ["awaiting_user", "stale"] as const) {
      vi.mocked(api.fetchNodeIO).mockClear();
      const { unmount } = renderHook(() =>
        useNodeRun("run-1", makeNode({ status }), 1, {}),
      );
      await flush();
      await advance(1000);
      expect(api.fetchNodeIO, status).toHaveBeenCalledTimes(2);
      unmount();
    }
  });

  it("polls IO every 5000ms for a terminal node", async () => {
    renderHook(() => useNodeRun("run-1", makeNode({ status: "completed" }), 1, {}));
    await flush();
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);

    await advance(4999);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
    await advance(1);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(2);
  });

  it("stops polling on unmount", async () => {
    const { unmount } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, {}),
    );
    await flush();
    unmount();
    await advance(5000);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
  });

  it("reads a past iteration once, without polling, even while the node runs", async () => {
    renderHook(() => useNodeRun("run-1", makeNode({ status: "running", iter: 4 }), 2, {}));
    await flush();
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
    expect(api.fetchNodeIO).toHaveBeenCalledWith("run-1", "n1", 2);

    await advance(10_000);
    expect(api.fetchNodeIO).toHaveBeenCalledTimes(1);
  });

  it("refetches when the selected iteration changes", async () => {
    const { rerender } = renderHook(
      ({ iter }) => useNodeRun("run-1", makeNode({ status: "running", iter: 3 }), iter, {}),
      { initialProps: { iter: 3 } },
    );
    await flush();
    expect(api.fetchNodeIO).toHaveBeenLastCalledWith("run-1", "n1", 3);

    rerender({ iter: 1 });
    await flush();
    expect(api.fetchNodeIO).toHaveBeenLastCalledWith("run-1", "n1", 1);
  });
});

describe("useNodeRun — mark complete (#490)", () => {
  it("occupies the verdict region with `pending` while the call is in flight", async () => {
    // Never settles: the point is that the region has a tenant DURING the call,
    // which is what killed the pre-#490 flicker.
    vi.mocked(api.markNodeDone).mockReturnValue(new Promise<never>(() => {}));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user", iter: 3 }), 3, {}),
    );
    await flush();

    await act(async () => {
      result.current.markComplete();
    });

    expect(result.current.markVerdict).toEqual({ iter: 3, kind: "pending" });
  });

  it("stamps the verdict with the SELECTED iter, not node.iter", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user", iter: 4 }), 2, {}),
    );
    await flush();

    await act(async () => {
      await result.current.markComplete();
    });
    expect(api.markNodeDone).toHaveBeenCalledWith("run-1", "n1", 2);
    expect(result.current.markVerdict).toEqual({ iter: 2, kind: "completed" });
  });

  it("carries a refusal verdict through verbatim", async () => {
    vi.mocked(api.markNodeDone).mockResolvedValue({
      kind: "refused",
      slug: "missing_outputs",
      recoverable: true,
      message: "outputs missing",
      missing: ["plan"],
      violations: [],
      body: null,
    });
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.markComplete();
    });
    expect(result.current.markVerdict).toMatchObject({
      iter: 1,
      kind: "refused",
      slug: "missing_outputs",
      recoverable: true,
      missing: ["plan"],
    });
  });

  it("turns a transport breakdown into an `error` verdict instead of swallowing it", async () => {
    vi.mocked(api.markNodeDone).mockRejectedValue(new Error("boom"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.markComplete();
    });
    expect(result.current.markVerdict).toEqual({ iter: 1, kind: "error", message: "boom" });
  });

  // CORE-405: a push the remote refused at the delivery answered `500
  // delivery_failed`; titled « Could not reach the daemon », it sent the reader
  // looking at the network.
  it("tells a push the remote refused apart from an unreachable daemon", async () => {
    const message =
      "failed to deliver w's work: push of the Run's branch to its remote failed: git push failed: remote rejected";
    vi.mocked(api.markNodeDone).mockRejectedValue(
      new ApiError(message, { status: 500, body: { error: "delivery_failed", message } }),
    );
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.markComplete();
    });
    expect(result.current.markVerdict).toEqual({ iter: 1, kind: "error", message, failure: "push" });
  });
});

describe("useNodeRun — release completion (#764)", () => {
  it("stamps the release verdict with the selected iteration", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user", iter: 4 }), 2, {}),
    );
    await flush();

    await act(async () => {
      await result.current.releaseCompletion();
    });

    expect(api.releaseNodeCompletion).toHaveBeenCalledWith("run-1", "n1", 2);
    expect(result.current.releaseVerdict).toBeNull();
  });

  it("surfaces a release refusal at the gesture", async () => {
    vi.mocked(api.releaseNodeCompletion).mockResolvedValue({
      kind: "refused",
      slug: "node_session_not_live",
      recoverable: true,
      message: "no live session",
    });
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "awaiting_user" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.releaseCompletion();
    });

    expect(result.current.releaseVerdict).toMatchObject({
      iter: 1,
      kind: "refused",
      slug: "node_session_not_live",
    });
  });
});

describe("useNodeRun — commands", () => {
  it("stops and starts the node by id", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.stop();
      await result.current.start();
    });
    expect(api.stopNode).toHaveBeenCalledWith("run-1", "n1");
    expect(api.startNode).toHaveBeenCalledWith("run-1", "n1");
  });

  it("swallows a command failure (best-effort)", async () => {
    vi.mocked(api.stopNode).mockRejectedValue(new Error("409"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await expect(result.current.stop()).resolves.toBeUndefined();
    });
  });

  it("sends the stale-banner actions scoped to the SELECTED iter", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "stale", iter: 5 }), 2, {}),
    );
    await flush();

    await act(async () => {
      await result.current.killStale();
      await result.current.restartIteration();
    });
    expect(api.killNode).toHaveBeenCalledWith("run-1", "n1", 2);
    expect(api.restartNode).toHaveBeenCalledWith("run-1", "n1", 2);
  });
});

describe("useNodeRun — retry", () => {
  it("retries a settled node with nothing downstream straight away, and signals the retry", async () => {
    const onRetryStarted = vi.fn();
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "failed" }), 1, { onRetryStarted }),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(api.retryNode).toHaveBeenCalledWith("run-1", "n1", undefined);
    expect(result.current.retryConfirm).toBeNull();
    expect(onRetryStarted).toHaveBeenCalledTimes(1);
  });

  // CORE-206: a Retry that ends a live session asks first, naming the node.
  it("asks on a running node with nothing downstream: it ends its live session", async () => {
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, { nodeName: "implement" }),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.retryConfirm).toEqual({
      title: "Retry node implement?",
      consequences: ["Ends its live session"],
      danger: true,
      actionLabel: "Retry",
    });
    expect(api.retryNode).not.toHaveBeenCalled();
  });

  it("asks for confirmation instead, and does NOT signal a retry that has not happened", async () => {
    vi.mocked(api.retryNodePreview).mockResolvedValue({
      downstream: ["b", "c"],
      affected_count: 2,
      with_artifacts: ["b"],
      sessions_ended: [],
    });
    const onRetryStarted = vi.fn();
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "completed" }), 1, { onRetryStarted }),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.retryConfirm?.title).toBe("Retry node n1?");
    expect(result.current.retryConfirm?.consequences).toEqual(["Resets 2 downstream nodes"]);
    expect(api.retryNode).not.toHaveBeenCalled();
    expect(onRetryStarted).not.toHaveBeenCalled();

    await act(async () => {
      await result.current.confirmRetry();
    });
    expect(result.current.retryConfirm).toBeNull();
    expect(api.retryNode).toHaveBeenCalledWith("run-1", "n1", undefined);
    expect(onRetryStarted).toHaveBeenCalledTimes(1);
  });

  it("tells the node's own sessions from the downstream ones the preview names", async () => {
    vi.mocked(api.retryNodePreview).mockResolvedValue({
      downstream: ["b"],
      affected_count: 0,
      with_artifacts: [],
      sessions_ended: [
        { node_id: "b", iter: 1 },
        { node_id: "n1", iter: 2 },
        { node_id: "b", iter: 3 },
      ],
    });
    const { result } = renderHook(() => useNodeRun("run-1", makeNode({ status: "completed" }), 1, {}));
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.retryConfirm?.consequences).toEqual(["Ends its live session", "Ends 2 downstream sessions"]);
    expect(api.retryNode).not.toHaveBeenCalled();
  });

  it("drops the confirmation without retrying on cancel", async () => {
    vi.mocked(api.retryNodePreview).mockResolvedValue({
      downstream: ["b"],
      affected_count: 1,
      with_artifacts: [],
      sessions_ended: [],
    });
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "running" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.retryConfirm?.consequences).toEqual(["Ends its live session", "Resets 1 downstream node"]);

    await act(async () => {
      result.current.cancelRetry();
    });
    expect(result.current.retryConfirm).toBeNull();
    expect(api.retryNode).not.toHaveBeenCalled();
  });

  it("surfaces a failed retry preview as an actionVerdict, sending nothing", async () => {
    vi.mocked(api.retryNodePreview).mockRejectedValue(new Error("run not found"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "failed" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.actionVerdict).toEqual({ action: "retry", message: "run not found" });
    expect(result.current.retryConfirm).toBeNull();
    expect(api.retryNode).not.toHaveBeenCalled();
  });

  // #487: the daemon's 409 must become a rendered verdict, not a swallowed error.
  it("surfaces a refused retry as an actionVerdict instead of swallowing it", async () => {
    vi.mocked(api.retryNode)
      .mockRejectedValue(
        new Error(
          "run r is Failed: no scheduling on a non-running run — resume the run first",
        ),
      );
    const onRetryStarted = vi.fn();
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "failed" }), 1, { onRetryStarted }),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.actionVerdict).toEqual({
      action: "retry",
      message: "run r is Failed: no scheduling on a non-running run — resume the run first",
    });
    // A refused retry did not revive the terminal.
    expect(onRetryStarted).not.toHaveBeenCalled();
  });

  it("surfaces a refused retry from the confirm path too", async () => {
    vi.mocked(api.retryNodePreview).mockResolvedValue({
      downstream: ["b"],
      affected_count: 1,
      with_artifacts: ["b"],
      sessions_ended: [],
    });
    vi.mocked(api.retryNode).mockRejectedValue(new Error("resume the run first"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "failed" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.retryConfirm?.consequences).toEqual(["Resets 1 downstream node"]);

    await act(async () => {
      await result.current.confirmRetry();
    });
    expect(result.current.retryConfirm).toBeNull();
    expect(result.current.actionVerdict).toEqual({
      action: "retry",
      message: "resume the run first",
    });
  });

  it("clears a prior refusal when a fresh retry is attempted", async () => {
    vi.mocked(api.retryNode).mockRejectedValueOnce(new Error("resume the run first"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "failed" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.actionVerdict?.message).toBe("resume the run first");

    // Second attempt succeeds (mock falls back to the resolved default): the stale
    // refusal must not linger.
    await act(async () => {
      await result.current.retry();
    });
    expect(result.current.actionVerdict).toBeNull();
  });

  it("surfaces a refused Start (force-spawn 409) as an actionVerdict", async () => {
    vi.mocked(api.startNode).mockRejectedValue(new Error("session cap reached"));
    const { result } = renderHook(() =>
      useNodeRun("run-1", makeNode({ status: "pending" }), 1, {}),
    );
    await flush();

    await act(async () => {
      await result.current.start();
    });
    expect(result.current.actionVerdict).toEqual({
      action: "start",
      message: "session cap reached",
    });
  });
});
