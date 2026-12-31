import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunBranches } from "../../shared/generated/RunBranches";

const fetchRunBranches = vi.fn();
vi.mock("../api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRunBranches: (id: string) => fetchRunBranches(id),
}));

const { rereadRunBranches, useFollowedRunBranches, useRunBranches } = await import("./useRunBranches");

const of = (target: string): RunBranches => ({
  edges: [{ source_node: "a", source_ports: ["out"], target_node: target, target_port: "in", laps: [], waits_for: [] }],
});

beforeEach(() => fetchRunBranches.mockReset());

describe("useFollowedRunBranches", () => {
  it("reads the branches of the Run on screen, for the panes beside it too", async () => {
    fetchRunBranches.mockResolvedValue(of("b"));
    const beside = renderHook(() => useRunBranches("r1"));
    const other = renderHook(() => useRunBranches("r2"));
    renderHook(() => useFollowedRunBranches("r1"));
    await waitFor(() => expect(beside.result.current.branches).toEqual(of("b")));
    expect(other.result.current.branches).toBeNull();
    expect(fetchRunBranches).toHaveBeenCalledTimes(1);
  });

  it("drops the late answer of a Run the reader left", async () => {
    let late: (b: RunBranches) => void = () => {};
    fetchRunBranches.mockImplementation((id: string) =>
      id === "r3" ? new Promise((resolve) => (late = resolve)) : Promise.resolve(of("new")),
    );
    const { result, rerender } = renderHook(({ id }) => useFollowedRunBranches(id), { initialProps: { id: "r3" } });
    rerender({ id: "r4" });
    await waitFor(() => expect(result.current).toEqual(of("new")));
    await act(async () => late(of("old")));
    expect(result.current).toEqual(of("new"));
  });

  it("tells a reading that failed from one that is on its way, and reads again on demand", async () => {
    fetchRunBranches.mockRejectedValueOnce(new Error("500"));
    const { result } = renderHook(() => useRunBranches("r5"));
    renderHook(() => useFollowedRunBranches("r5"));
    expect(result.current).toMatchObject({ branches: null, failed: false });
    await waitFor(() => expect(result.current).toMatchObject({ branches: null, failed: true }));

    fetchRunBranches.mockResolvedValueOnce(of("b"));
    act(() => result.current.retry());
    expect(result.current.failed).toBe(false);
    await waitFor(() => expect(result.current).toMatchObject({ branches: of("b"), failed: false }));

    // The answer read before stays through a failure.
    fetchRunBranches.mockRejectedValueOnce(new Error("500"));
    act(() => result.current.retry());
    await waitFor(() => expect(result.current).toMatchObject({ branches: of("b"), failed: true }));
  });

  it("reads again on demand the Run on screen, and only that one", async () => {
    fetchRunBranches.mockResolvedValueOnce(of("b"));
    const { result } = renderHook(() => useFollowedRunBranches("r6"));
    await waitFor(() => expect(result.current).toEqual(of("b")));
    rereadRunBranches("r7");
    expect(fetchRunBranches).toHaveBeenCalledTimes(1);
    fetchRunBranches.mockResolvedValueOnce(of("c"));
    act(() => rereadRunBranches("r6"));
    await waitFor(() => expect(result.current).toEqual(of("c")));
  });

  it("drops the answer of a reading started before the last one that answered", async () => {
    let late: (b: RunBranches) => void = () => {};
    fetchRunBranches.mockReturnValueOnce(new Promise((resolve) => (late = resolve)));
    const { result } = renderHook(() => useFollowedRunBranches("r8"));
    fetchRunBranches.mockResolvedValueOnce(of("saved"));
    act(() => rereadRunBranches("r8"));
    await waitFor(() => expect(result.current).toEqual(of("saved")));
    await act(async () => late(of("before the save")));
    expect(result.current).toEqual(of("saved"));
  });

  it("asks nothing for a pipeline shown without a Run", () => {
    const { result } = renderHook(() => useFollowedRunBranches(null));
    expect(result.current).toBeNull();
    expect(fetchRunBranches).not.toHaveBeenCalled();
  });
});
