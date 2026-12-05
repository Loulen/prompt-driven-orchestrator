/**
 * API 0.46: a Run stopped while it waited for a Runner never had one; its
 * Reopen is greyed with why (the daemon refuses it), Retry all stays offered.
 */
import { renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import { NEVER_HAD_A_RUNNER, useCanvasRunActions } from "./useCanvasRunActions";

vi.mock("../../review/store/useReviewUnread", () => ({ useReviewSeen: () => null }));
vi.mock("../../session/store/useRunShell", () => ({ useRunShell: () => ({ open: vi.fn() }) }));
vi.mock("../../run/store/gestureRightsStore", () => ({ useWhyNotOnRun: () => () => undefined }));

function halted(extra: Partial<RunState> = {}): RunState {
  return { run_id: "20261203-181200-ab12cd3", status: "halted", nodes: {}, node_defs: [], ...extra } as unknown as RunState;
}

describe("useCanvasRunActions", () => {
  it("greys the Reopen of a Run stopped while it waited for a Runner, not its Retry all", () => {
    const { result } = renderHook(() => useCanvasRunActions(halted({ never_had_a_runner: true })));
    expect(result.current.finishedRun).toBe(true);
    expect(result.current.reopenRefused).toBe(NEVER_HAD_A_RUNNER);
    expect(result.current.retryAllRefused).toBeUndefined();
  });

  it("offers the Reopen of a Run that had a Runner", () => {
    const { result } = renderHook(() => useCanvasRunActions(halted()));
    expect(result.current.reopenRefused).toBeUndefined();
  });
});
