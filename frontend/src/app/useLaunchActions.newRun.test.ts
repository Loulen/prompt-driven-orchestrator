/** API 0.22: the app shell's New Run is the one an extension's UI opens. */
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import type { Front } from "./frontLayer";
import { useLaunchActions } from "./useLaunchActions";
import { openNewRun } from "../shared/extensions/newRun";
import { RUN_INTENT } from "../run/components/NewRunModal";

/** The shell's order of New Run and the surfaces: Settings, say, open or not. */
function mount(surfaceOpen = false) {
  return renderHook(() => {
    const [front, setFront] = useState<Front>("surface");
    const [raiseNewRun] = useState(() => vi.fn(() => setFront("newRun")));
    const launch = useLaunchActions({
      triggers: [],
      triggersPaused: false,
      selectRun: vi.fn(),
      setSelectedTriggerId: vi.fn(),
      setSelectedRunId: vi.fn(),
      setSelectedNodeId: vi.fn(),
      setTriggerOpenedTabId: vi.fn(),
      surfaces: { front, surfaceOpen, raiseNewRun },
    });
    return { ...launch, raiseNewRun, openSurface: () => setFront("surface") };
  });
}

describe("useLaunchActions — New Run opened by an extension", () => {
  it("opens the modal on the prefill it is handed", () => {
    const { result, unmount } = mount();
    act(() => {
      openNewRun({ project: "p1", name: "n", extension: "test", data: { cle: 1 } });
    });
    expect(result.current.newRunModalOpen).toBe(true);
    // Never over the one already open: its draft stays whole.
    let again = true;
    act(() => {
      again = openNewRun({ name: "other" });
    });
    expect(again).toBe(false);
    expect(result.current.openIntent).toEqual({
      kind: "run",
      prefill: { project: "p1", name: "n", extension: "test", data: { cle: 1 } },
    });
    // Closed, it opens again.
    act(() => result.current.handleCloseNewRunModal());
    let reopened = false;
    act(() => {
      reopened = openNewRun({ name: "other" });
    });
    expect(reopened).toBe(true);
    unmount();
    expect(openNewRun()).toBe(false);
  });

  it("opens a plain New Run without a prefill", () => {
    const { result, unmount } = mount();
    act(() => {
      openNewRun();
    });
    expect(result.current.newRunModalOpen).toBe(true);
    expect(result.current.openIntent).toBe(RUN_INTENT);
    unmount();
  });
});

describe("useLaunchActions — New Run and the surfaces", () => {
  it("opens in front of the surface on screen", () => {
    const { result } = mount(true);
    act(() => result.current.openNewRunModal({ kind: "run" }));
    expect(result.current.newRunModalOpen).toBe(true);
    expect(result.current.behind).toEqual({ newRun: false, surface: true });
  });

  it("asked again from behind, comes back with its draft: the intent that seeds it is the same", () => {
    const { result } = mount(true);
    act(() => result.current.openNewRunModal({ kind: "run" }));
    const seeded = result.current.openIntent;
    act(() => result.current.openSurface());
    expect(result.current.behind).toEqual({ newRun: true, surface: false });

    act(() => result.current.openNewRunModal({ kind: "run" }));
    expect(result.current.behind).toEqual({ newRun: false, surface: true });
    expect(result.current.openIntent).toBe(seeded);
  });

  it("asked from behind for something else (a pipeline, a Trigger), opens on it", () => {
    const { result } = mount(true);
    act(() => result.current.openNewRunModal({ kind: "run" }));
    act(() => result.current.openSurface());
    act(() => result.current.openNewRunModal({ kind: "run", pipelineId: "p1" }));
    expect(result.current.openIntent).toEqual({ kind: "run", pipelineId: "p1" });
    act(() => result.current.openSurface());
    act(() => result.current.openNewRunModal({ kind: "new-trigger" }));
    expect(result.current.openIntent).toEqual({ kind: "new-trigger" });
  });

  it("an extension refused because New Run is open behind brings it in front", () => {
    const { result } = mount(true);
    act(() => result.current.openNewRunModal({ kind: "run" }));
    act(() => result.current.openSurface());
    let opened = true;
    act(() => {
      opened = openNewRun({ name: "other" });
    });
    expect(opened).toBe(false);
    expect(result.current.behind.newRun).toBe(false);
    expect(result.current.openIntent).toEqual({ kind: "run" });
  });
});
