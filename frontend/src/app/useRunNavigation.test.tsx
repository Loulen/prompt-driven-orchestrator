// CORE-376 — a Run opens on its Nœud d'atterrissage: the node waiting for
// someone, else a failed one, else a running one, else the Run's panel; once,
// and never over a node the user selected.
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../shared/generated/RunState";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { outOfLaps } from "../pipeline/model/loopDecision.fixture";
import { useRunNavigation } from "./useRunNavigation";
import { useLandedNode } from "../run/store/landedNode";

const initial = useEditStore.getState();

function run(id: string, statuses: Record<string, string>): RunState {
  return {
    run_id: id,
    name: id,
    pipeline_name: "p",
    nodes: Object.fromEntries(Object.entries(statuses).map(([node, status]) => [node, { node_id: node, status }])),
    node_defs: Object.keys(statuses).map((node) => ({ id: node, name: node })),
  } as unknown as RunState;
}

function runTab(runId: string): OpenPipeline {
  return {
    id: `__run__${runId}`,
    scope: "run",
    runId,
    pipeline: { nodes: [], edges: [] },
    prompts: {},
    diagnostics: [],
    dirty: false,
    externalDirty: false,
    libraryId: null,
    libraryScope: null,
  } as unknown as OpenPipeline;
}

/** The editor opens the Run's tab, nothing selected in it (as a fresh tab does). */
function openRunPipeline(runId: string) {
  useEditStore.setState((s) => ({
    openTabs: s.openTabs.some((t) => t.runId === runId) ? s.openTabs : [...s.openTabs, runTab(runId)],
    activeTabId: `__run__${runId}`,
    selection: { kind: "none", id: null },
  }));
  return Promise.resolve();
}

function setup() {
  const selectRun = vi.fn();
  const hook = renderHook(
    ({ selectedRun }: { selectedRun: RunState | null }) =>
      useRunNavigation({
        selectedRun,
        selectRun,
        setSelectedTriggerId: () => {},
        setSelectedRunId: () => {},
        setSelectedNodeId: () => {},
      }),
    { initialProps: { selectedRun: null as RunState | null } },
  );
  return hook;
}

function selected() {
  return useEditStore.getState().selection;
}

beforeEach(() => {
  useEditStore.setState({
    openTabs: [],
    activeTabId: null,
    selection: { kind: "none", id: null },
    tabSelections: {},
    openRunPipeline: vi.fn(openRunPipeline),
  });
});

afterEach(() => {
  useEditStore.setState(initial, true);
  useLandedNode.getState().forget();
});

describe("the Nœud d'atterrissage", () => {
  it("is the node waiting for someone, before a failed or a running one", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "running", b: "failed", c: "awaiting_user" }) });
    expect(selected()).toEqual({ kind: "node", id: "c" });
  });

  it("else a failed node, else a running one", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "running", b: "failed" }) });
    expect(selected()).toEqual({ kind: "node", id: "b" });

    await act(() => result.current.handleSelectRun("r2"));
    rerender({ selectedRun: run("r2", { a: "completed", b: "running" }) });
    expect(selected()).toEqual({ kind: "node", id: "b" });
  });

  it("is none for a Run without an active node: its panel shows", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "completed", b: "completed" }) });
    expect(selected()).toEqual({ kind: "none", id: null });
  });

  it("is none for a Run out of laps, whose banner is in its panel, even with a node at work (CORE-753)", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("run-1"));
    rerender({ selectedRun: outOfLaps() });
    expect(selected()).toEqual({ kind: "none", id: null });

    // Back on it, on the node the app had chosen while the loop still ran.
    act(() => useEditStore.getState().setSelection({ kind: "node", id: "docs" }));
    act(() => useLandedNode.getState().land("run-1", "docs"));
    vi.mocked(useEditStore.getState().openRunPipeline).mockResolvedValue(undefined);
    await act(() => result.current.handleSelectRun("run-1"));
    expect(selected()).toEqual({ kind: "none", id: null });
  });

  it("waits for the Run's state to arrive, and never replaces a node the user selected meanwhile", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    act(() => useEditStore.getState().setSelection({ kind: "node", id: "a" }));
    rerender({ selectedRun: run("r1", { a: "completed", b: "awaiting_user" }) });
    expect(selected()).toEqual({ kind: "node", id: "a" });
  });

  it("is selected once: a live update never selects again", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "awaiting_user", b: "pending" }) });
    expect(selected()).toEqual({ kind: "node", id: "a" });

    act(() => useEditStore.getState().setSelection({ kind: "none", id: null }));
    rerender({ selectedRun: run("r1", { a: "awaiting_user", b: "failed" }) });
    expect(selected()).toEqual({ kind: "none", id: null });
  });

  it("is remembered as landed, not chosen, until a gesture names the node (CORE-489)", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "running", b: "pending" }) });
    expect(useLandedNode.getState().landed).toEqual({ r1: "a" });

    await act(() => result.current.handleSelectRun("r1", { land: false }));
    expect(useLandedNode.getState().landed).toEqual({});
  });

  it("gives way to a gesture that names its node (a link toward a node)", async () => {
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1", { land: false }));
    rerender({ selectedRun: run("r1", { a: "awaiting_user" }) });
    expect(selected()).toEqual({ kind: "none", id: null });
  });

  it("waits for the Run's own tab: the state of a Run still opening selects nothing in another tab", async () => {
    useEditStore.setState({ openRunPipeline: vi.fn(() => Promise.resolve()) });
    const { result, rerender } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    rerender({ selectedRun: run("r1", { a: "awaiting_user" }) });
    expect(selected()).toEqual({ kind: "none", id: null });

    act(() => void openRunPipeline("r1"));
    rerender({ selectedRun: run("r1", { a: "awaiting_user" }) });
    expect(selected()).toEqual({ kind: "node", id: "a" });
  });
});
