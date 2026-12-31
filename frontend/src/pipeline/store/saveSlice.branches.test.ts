import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunBranches } from "../../shared/generated/RunBranches";
import type { EditorPipelineDef } from "../model/pipeline";

const fetchRunBranches = vi.fn();
const pipeline = { name: "p", variables: {}, nodes: [], edges: [] } as unknown as EditorPipelineDef;
vi.mock("../../run/api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRunBranches: (id: string) => fetchRunBranches(id),
}));
const saveRunPipeline = vi.fn();
vi.mock("../../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  saveRunPipeline: () => saveRunPipeline(),
  fetchRunPipeline: () => Promise.resolve({ scope: "run", pipeline, prompts: {}, diagnostics: [] }),
}));

const { useEditStore } = await import("./editStore");
const { useFollowedRunBranches } = await import("../../run/store/useRunBranches");

const of = (target: string): RunBranches => ({
  edges: [{ source_node: "a", source_ports: ["out"], target_node: target, target_port: "in", laps: [], waits_for: [] }],
});

beforeEach(() => {
  fetchRunBranches.mockReset();
  saveRunPipeline.mockReset();
  useEditStore.setState({
    openTabs: [{ id: "tab", scope: "run", pipeline, prompts: {}, diagnostics: [], dirty: true, externalDirty: false, runId: "r1", runEditing: true }],
    activeTabId: "tab",
  });
});

describe("the branches of a Run whose pipeline is written", () => {
  it.each([
    ["Save for this run", () => useEditStore.getState().save("tab")],
    ["Reload changes", () => useEditStore.getState().reloadFromLibrary("tab", "name: p\n")],
  ])("are read again once it is, with no event to say so: %s", async (_, write) => {
    fetchRunBranches.mockResolvedValue(of("before"));
    const { result, unmount } = renderHook(() => useFollowedRunBranches("r1"));
    await waitFor(() => expect(result.current).toEqual(of("before")));

    saveRunPipeline.mockImplementation(async () => {
      // What the daemon answers from the save on.
      fetchRunBranches.mockResolvedValue(of("after"));
    });
    await act(async () => void (await write()));
    await waitFor(() => expect(result.current).toEqual(of("after")));
    expect(fetchRunBranches).toHaveBeenCalledTimes(2);
    unmount();
  });
});
