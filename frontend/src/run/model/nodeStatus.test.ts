import { describe, expect, it } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { MarkNodeDoneRefusal } from "../api/completion";
import type { MarkVerdict } from "../store/useNodeRun";
import {
  abnormalSessionEnd,
  callFailureTitle,
  deliveryFailureOf,
  exitedCleanly,
  PUSH_FAILED_CAUSE,
  retryVerb,
  terminalPlaceholder,
  iterationStartOnShow,
  iterationStatusOnShow,
  terminalShown,
  verdictHeadline,
  verdictTone,
} from "./nodeStatus";

describe("terminalPlaceholder", () => {
  it("says in English that a pending node has not started yet", () => {
    const node = { node_id: "asker", status: "pending", iter: 1 } as NodeState;
    expect(terminalPlaceholder(node)).toBe("Not started yet");
  });

  it("says what the item on screen waits for, whatever its node does", () => {
    const node = { node_id: "item", status: "running", iter: 1 } as NodeState;
    expect(terminalPlaceholder(node, "waiting")).toBe("Waiting for a free session slot");
  });
});

describe("iterationStatusOnShow", () => {
  const row = { iter: 1, status: "running", started_at: null, completed_at: null };

  // CORE-527: a throttled Restart leaves the row `running` under a waiting node.
  it("reads the current row of a waiting node as waiting", () => {
    const node = { node_id: "w", status: "waiting", iter: 1, iterations: [row] } as unknown as NodeState;
    expect(iterationStatusOnShow(node, 1)).toBe("waiting");
  });

  it("falls back on the node's status without a row", () => {
    const node = { node_id: "w", status: "waiting", iter: 1, iterations: [] } as unknown as NodeState;
    expect(iterationStatusOnShow(node, 1)).toBe("waiting");
  });
});

describe("iterationStartOnShow", () => {
  const T0 = "2026-12-24T11:40:00.000Z";
  const T1 = "2026-12-24T11:49:22.204Z";

  it("reads the node's start for the current iteration whose row lacks it", () => {
    const node = {
      node_id: "n",
      status: "running",
      iter: 2,
      started_at: T1,
      iterations: [
        { iter: 1, status: "completed", started_at: T0, completed_at: T0 },
        { iter: 2, status: "running", started_at: null, completed_at: null },
      ],
    } as unknown as NodeState;
    expect(iterationStartOnShow(node, 2)).toBe(T1);
  });

  it("reads an older iteration's own start", () => {
    const node = {
      node_id: "n",
      status: "running",
      iter: 2,
      started_at: T1,
      iterations: [
        { iter: 1, status: "completed", started_at: T0, completed_at: T0 },
        { iter: 2, status: "running", started_at: T1, completed_at: null },
      ],
    } as unknown as NodeState;
    expect(iterationStartOnShow(node, 1)).toBe(T0);
  });

  it("knows no start without a row", () => {
    const node = { node_id: "n", status: "running", iter: 1, started_at: T1, iterations: [] } as unknown as NodeState;
    expect(iterationStartOnShow(node, 1)).toBeNull();
  });
});

describe("terminalShown", () => {
  it("attaches no terminal before the node starts", () => {
    expect(terminalShown({ status: "pending", iter: 1 }, 1)).toBe(false);
  });

  // CORE-527: a waiting node holds no session; keystrokes must reach nothing.
  it("attaches no terminal to the current iteration of a waiting node", () => {
    expect(terminalShown({ status: "waiting", iter: 2 }, 2)).toBe(false);
  });

  it("still reads an older iteration of a waiting node", () => {
    expect(terminalShown({ status: "waiting", iter: 2 }, 1)).toBe(true);
  });

  // CORE-675: its siblings work, it holds no session.
  it("attaches no terminal to an item that waits for a slot", () => {
    const row = (iter: number, status: string) => ({ iter, status, started_at: null, completed_at: null });
    const node = { status: "running", iter: 1, iterations: [row(1, "running"), row(2, "waiting")] } as unknown as NodeState;
    expect([1, 2].map((iter) => terminalShown(node, iter))).toEqual([true, false]);
  });

  it("attaches to a running node", () => {
    expect(terminalShown({ status: "running", iter: 1 }, 1)).toBe(true);
  });
});

// CORE-405: a push the remote refused is no unreachable daemon.
describe("verdictHeadline of a call that produced no verdict", () => {
  it("names a failed push, then a failed delivery, and only then an unreachable daemon", () => {
    expect(verdictHeadline({ kind: "error", message: "rejected", failure: "push" })).toBe(
      "Push to origin failed — rejected",
    );
    expect(verdictHeadline({ kind: "error", message: "commit failed", failure: "delivery" })).toBe(
      "Delivery failed — commit failed",
    );
    expect(verdictHeadline({ kind: "error", message: "Failed to fetch" })).toBe(
      "Could not reach the daemon — Failed to fetch",
    );
    expect(callFailureTitle(undefined)).toBe("Could not reach the daemon");
  });

  it("reads a delivery's cause as a push when it says so", () => {
    expect(deliveryFailureOf(`could not deliver w iter-1: ${PUSH_FAILED_CAUSE}: git push failed`)).toBe("push");
    expect(deliveryFailureOf("could not deliver w iter-1: git add -A failed")).toBe("delivery");
  });
});

describe("a final refusal of Approve", () => {
  const verdict = (slug: MarkNodeDoneRefusal): MarkVerdict => ({
    kind: "refused",
    slug,
    recoverable: false,
    message: "why",
    missing: [],
    violations: [],
    body: {},
  });

  // CORE-723: the transition guard refuses without touching the node.
  it("fails no node when the daemon only turned the completion down", () => {
    expect(verdictHeadline(verdict("completion_rejected"))).toBe("Refused — why");
    expect(verdictTone(verdict("completion_rejected"))).toBe("stopped");
  });

  it("says the node is now failed for any other cause", () => {
    expect(verdictHeadline(verdict("delivery_failed"))).toBe("Refused, the node is now failed — why");
    expect(verdictTone(verdict("delivery_failed"))).toBe("failed");
  });
});

// CORE-405: « work presumed intact » only when nothing says otherwise.
describe("abnormalSessionEnd", () => {
  it("names how a session told dead by its Runner ended, when that puts its work in doubt", () => {
    expect(abnormalSessionEnd("session_died: the session s ended with exit code 3 on Runner r1")).toBe(
      "exit code 3",
    );
    expect(abnormalSessionEnd("session_died: the session s was killed by signal 9 on Runner r1")).toBe(
      "killed by signal 9",
    );
    expect(abnormalSessionEnd("session_died: the session s ended, its exit status unknown on Runner r1")).toBe(
      "exit status unknown",
    );
    expect(
      abnormalSessionEnd("session_died: the session s closed before its exit status could be read on Runner r1"),
    ).toBe("exit status not read");
  });

  it("says nothing of a clean exit, a session found gone, or no reason", () => {
    expect(abnormalSessionEnd("session_died: the session s ended with exit code 0 on Runner r1")).toBeNull();
    expect(abnormalSessionEnd("session_died: tmux session pdo-r-n-iter-1 no longer exists")).toBeNull();
    expect(abnormalSessionEnd(null)).toBeNull();
  });
});

describe("exitedCleanly", () => {
  it("establishes the work intact only for a harness that exited with code 0", () => {
    expect(exitedCleanly("session_died: the session s ended with exit code 0 on Runner r1")).toBe(true);
    expect(exitedCleanly("session_died: the session s ended with exit code 01 on Runner r1")).toBe(false);
    expect(exitedCleanly("session_died: the session s ended with exit code 3 on Runner r1")).toBe(false);
    expect(exitedCleanly("session_died: tmux session pdo-r-n-iter-1 no longer exists")).toBe(false);
    expect(exitedCleanly(null)).toBe(false);
  });
});

// FP of CORE-492: Reopen, Retry and « relaunch the node » named one gesture.
describe("retryVerb", () => {
  const lost = "runner_lost: the Runner r1 was declared lost by its provider (its process exited)";
  it("is Relaunch for an interrupted node whose Runner was lost", () => {
    expect(retryVerb("interrupted", lost, "Reopen")).toBe("Relaunch");
    expect(retryVerb("interrupted", lost, "Retry")).toBe("Relaunch");
  });
  it("keeps the surface's own verb otherwise", () => {
    expect(retryVerb("interrupted", "tmux gone", "Reopen")).toBe("Reopen");
    expect(retryVerb("interrupted", null, "Retry")).toBe("Retry");
    expect(retryVerb("failed", lost, "Retry")).toBe("Retry");
  });
});
