import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { Trigger } from "../shared/generated/Trigger";
import { useLaunchActions } from "./useLaunchActions";
import { askCenter } from "../pipeline/store/centerAsk";

const fireTrigger = vi.fn();
vi.mock("../trigger/api/triggers", () => ({ fireTrigger: (...a: unknown[]) => fireTrigger(...a) }));
vi.mock("../pipeline/store/editStore", () => ({
  useEditStore: (pick: (s: { openPipeline: () => void }) => unknown) => pick({ openPipeline: () => {} }),
}));

const trigger = { id: "trg-1", name: "Nightly", pipeline_id: "p1" } as Trigger;

function setup(triggersPaused: boolean, setSelectedTriggerId = vi.fn()) {
  return renderHook(() =>
    useLaunchActions({
      triggers: [trigger],
      triggersPaused,
      selectRun: vi.fn(),
      setSelectedTriggerId,
      setSelectedRunId: vi.fn(),
      setSelectedNodeId: vi.fn(),
      setTriggerOpenedTabId: vi.fn(),
      surfaces: { front: "surface", surfaceOpen: false, raiseNewRun: vi.fn() },
    }),
  );
}

describe("useLaunchActions — Run now (#341, #348)", () => {
  beforeEach(() => {
    fireTrigger.mockReset();
    fireTrigger.mockResolvedValue({ fired: true, ok: true });
  });

  it("fires at once while the Triggers run", async () => {
    const { result } = setup(false);
    await act(() => result.current.handleRunNowTrigger(trigger));
    expect(fireTrigger).toHaveBeenCalledWith("trg-1");
    expect(result.current.pausedFire).toBeNull();
  });

  it("shows the Trigger once fired, unless something else was opened meanwhile (CORE-706)", async () => {
    const setSelectedTriggerId = vi.fn();
    const { result } = setup(false, setSelectedTriggerId);
    await act(() => result.current.handleRunNowTrigger(trigger));
    expect(setSelectedTriggerId).toHaveBeenCalledTimes(1);

    fireTrigger.mockImplementationOnce(async () => void askCenter("other"));
    await act(() => result.current.handleRunNowTrigger(trigger));
    expect(setSelectedTriggerId).toHaveBeenCalledTimes(1);
  });

  it("shows the last of two Triggers fired, whichever answers first (CORE-706)", async () => {
    const setSelectedTriggerId = vi.fn();
    const { result } = setup(false, setSelectedTriggerId);
    const answers = new Map<string, () => void>();
    fireTrigger.mockImplementation((id: string) => new Promise<void>((resolve) => answers.set(id, resolve)));
    for (const id of ["trg-1", "trg-2"]) {
      act(() => void result.current.handleRunNowTrigger({ ...trigger, id }));
      await waitFor(() => expect(answers.has(id)).toBe(true));
    }
    await act(async () => answers.get("trg-1")!());
    expect(setSelectedTriggerId).not.toHaveBeenCalled();
    await act(async () => answers.get("trg-2")!());
    expect(setSelectedTriggerId.mock.calls).toEqual([["trg-2"]]);
  });

  it("asks first while the Triggers are paused, and fires once confirmed", async () => {
    const { result } = setup(true);
    await act(() => result.current.handleRunNowTrigger(trigger));
    expect(fireTrigger).not.toHaveBeenCalled();
    expect(result.current.pausedFire).toBe(trigger);

    act(() => result.current.confirmPausedFire());
    expect(result.current.pausedFire).toBeNull();
    await waitFor(() => expect(fireTrigger).toHaveBeenCalledWith("trg-1"));
  });

  it("fires nothing when the confirmation is cancelled", async () => {
    const { result } = setup(true);
    await act(() => result.current.handleRunNowTrigger(trigger));
    act(() => result.current.cancelPausedFire());
    expect(result.current.pausedFire).toBeNull();
    expect(fireTrigger).not.toHaveBeenCalled();
  });
});
