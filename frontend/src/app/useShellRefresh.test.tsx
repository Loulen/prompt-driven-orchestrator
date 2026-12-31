// The snap to a live Run's latest node acts only on the Run shown: right after
// another Run's tab became the active one, the previous live Run (its state
// still the loaded one) must not lend it its node (CORE-376).
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { RunState } from "../shared/generated/RunState";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { outOfLaps } from "../pipeline/model/loopDecision.fixture";
import { useShellRefresh } from "./useShellRefresh";
import { useLandedNode } from "../run/store/landedNode";

const initial = useEditStore.getState();

function run(id: string, status: string, nodes: Record<string, string>): RunState {
  return {
    run_id: id,
    name: id,
    pipeline_name: "p",
    status,
    nodes: Object.fromEntries(
      Object.entries(nodes).map(([node, s]) => [node, { node_id: node, status: s, started_at: "2026-11-30T10:00:00Z" }]),
    ),
    node_defs: Object.keys(nodes).map((node) => ({ id: node, name: node })),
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

const noop = () => {};

function render(selectedRun: RunState | null) {
  return renderHook(
    ({ selectedRun }: { selectedRun: RunState | null }) =>
      useShellRefresh({
        status: "reconnecting",
        selectedRun,
        refreshRuns: noop,
        refreshSessions: noop,
        refreshTriggers: noop,
        refreshProjects: noop,
        hydrateTriggersPause: noop,
        refreshUpdateStatus: noop,
      }),
    { initialProps: { selectedRun } },
  );
}

const asking = run("ask", "awaiting_user", { waiter: "awaiting_user" });

describe("useShellRefresh: the snap to a live node", () => {
  beforeEach(() => {
    useEditStore.setState({
      openTabs: [runTab("ask"), runTab("done")],
      activeTabId: "__run__ask",
      selection: { kind: "none", id: null },
    });
  });
  afterEach(() => {
    useEditStore.setState(initial, true);
    useLandedNode.getState().forget();
  });

  it("selects the live Run's latest node when its tab is the one shown", () => {
    render(asking);
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "waiter" });
  });

  it("marks the node it snaps to as chosen by the app, not a person (CORE-489)", () => {
    render(asking);
    expect(useLandedNode.getState().landed).toEqual({ ask: "waiter" });
  });

  it("leaves another Run's tab alone while that Run's state is still loading", () => {
    useEditStore.setState({ activeTabId: "__run__done" });
    const hook = render(asking);
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
    // Its state arrives: a finished Run, its panel shows (nothing selected).
    hook.rerender({ selectedRun: run("done", "completed", { runner: "completed" }) });
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
  });

  it("leaves the pane to the banner of a Run out of laps, a node at work beside the loop or not (CORE-753)", () => {
    const run = outOfLaps({ run_id: "ask" });
    render(run);
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
  });

  it("gives way to that banner on the finished node it had chosen, never on one a person chose", () => {
    const hook = render(run("ask", "running", { tester: "running" }));
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "tester" });
    hook.rerender({ selectedRun: outOfLaps({ run_id: "ask" }) });
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });

    act(() => useEditStore.getState().setSelection({ kind: "node", id: "tester" }));
    hook.rerender({ selectedRun: outOfLaps({ run_id: "ask" }) });
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "tester" });
  });
});
