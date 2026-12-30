import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { OpenPipeline, Selection as CanvasSelection } from "../../pipeline/store/editState";
import { useBugReport } from "../../platform/store/bugReport";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { RunState } from "../../shared/generated/RunState";
import type { Trigger } from "../../shared/generated/Trigger";
import { selectionOf, type SelectionSources } from "../selection";
import { usePaletteHost, type PaletteSelection } from "./paletteHost";
import { bugReportPrefill, paletteSelection, usePaletteHostSync } from "./usePaletteHostSync";
import { MISSING_REFRESH_MS, useSelectionMissingOutputs } from "./useSelectionMissingOutputs";

const fetchNodeIOMock = vi.fn();
vi.mock("../../run/api/nodes", () => ({
  fetchNodeIO: (...args: unknown[]) => fetchNodeIOMock(...args),
}));

const runWith = (iteration: Record<string, unknown>, status = "running") =>
  ({
    run_id: "r1",
    status: "running",
    pipeline_name: "p",
    node_defs: [{ id: "design", name: "design", node_type: "agent" }],
    nodes: {
      design: { node_id: "design", status, iter: 1, iterations: [{ iter: 1, status, started_at: null, completed_at: null, ...iteration }] },
    },
  }) as unknown as RunState;

const select = (run: RunState) =>
  paletteSelection({
    selected: { kind: "run", runId: "r1" },
    selectedTrigger: null,
    selectedRun: run,
    editTab: { runId: "r1" } as never,
    canvas: { kind: "node", id: "design" },
    pipelines: [],
  });

describe("the selected node, as the command field reads it", () => {
  it("is releasable when its latest iteration is interactive and its session lives", () => {
    const sel = select(runWith({ interactive: true, completion_released: false }));
    expect(sel).toMatchObject({ kind: "node", node: { releasable: true, released: false } });
  });

  it("is not releasable off an interactive iteration, nor once it ended", () => {
    expect(select(runWith({ interactive: false }))).toMatchObject({ node: { releasable: false } });
    expect(select(runWith({ interactive: true }, "failed"))).toMatchObject({ node: { releasable: false } });
  });

  it("says when its Auto-approve is armed", () => {
    expect(select(runWith({ interactive: true, completion_released: true }))).toMatchObject({ node: { released: true } });
  });
});

describe("the selection follows the tab in front (CORE-712)", () => {
  const runTab = (runId: string) => ({ id: `__run__${runId}`, scope: "run", runId }) as OpenPipeline;
  const deployTab = { id: "deploy", scope: "instance", pipeline: { name: "deploy" } } as OpenPipeline;
  const versionTab = { ...deployTab, id: "deploy@3", version: { version: 3 } } as unknown as OpenPipeline;
  const nightly = { id: "t1", pipeline_name: "deploy" } as Trigger;
  const pipelines = [{ id: "deploy", name: "Deploy" }] as PipelineListEntry[];
  const noNode: CanvasSelection = { kind: "none", id: null };
  const onNode: CanvasSelection = { kind: "node", id: "design" };

  /** What the shell hands the command field with `activeTab` in front, the state of `r1` still held. */
  const shellWith = (
    activeTab: OpenPipeline | undefined,
    { canvas = noNode, trigger = null, ...sources }: Partial<SelectionSources> & { canvas?: CanvasSelection; trigger?: Trigger | null } = {},
  ) => ({
    selected: selectionOf({ activeTab, shownPage: null, triggerId: null, triggerTabId: null, ...sources }),
    selectedTrigger: trigger,
    selectedRun: runWith({}),
    editTab: activeTab,
    canvas,
    pipelines,
  });

  it("is the pipeline in front, not the Run left behind it", () => {
    expect(paletteSelection(shellWith(deployTab))).toEqual({
      kind: "pipeline",
      pipeline: { id: "deploy", name: "Deploy", attributes: {} },
    });
  });

  it("is the pipeline in front, even with a node of the Run's name selected on its canvas", () => {
    expect(paletteSelection(shellWith(deployTab, { canvas: onNode }))).toMatchObject({ kind: "pipeline" });
  });

  it("is nothing on the home, a mounted page or a pipeline's version", () => {
    expect(paletteSelection(shellWith(undefined))).toBeNull();
    expect(paletteSelection(shellWith(runTab("r1"), { shownPage: "report" }))).toBeNull();
    expect(paletteSelection(shellWith(versionTab))).toBeNull();
  });

  it("is nothing on a Run's tab until that Run's state is the one held", () => {
    expect(paletteSelection(shellWith(runTab("r2")))).toBeNull();
  });

  it("is the Run in front, or the node selected on its canvas", () => {
    expect(paletteSelection(shellWith(runTab("r1")))).toMatchObject({ kind: "run", run: { id: "r1" } });
    expect(paletteSelection(shellWith(runTab("r1"), { canvas: onNode }))).toMatchObject({ kind: "node", node: { id: "design" } });
  });

  it("is the Trigger that opened the pipeline in front, nothing once it is no longer listed", () => {
    const opened = { triggerId: "t1", triggerTabId: "deploy" };
    expect(paletteSelection(shellWith(deployTab, { ...opened, trigger: nightly }))).toEqual({ kind: "trigger", trigger: nightly });
    expect(paletteSelection(shellWith(deployTab, opened))).toBeNull();
  });

  it("reaches the command field and the Bug report window as the tab changes", () => {
    const noop = () => {};
    const shell = {
      runs: [],
      triggers: [],
      openRun: noop,
      openTrigger: noop,
      openNewRunModal: noop,
      openSettings: noop,
      openStats: noop,
      closeSurfaces: noop,
    };
    const { rerender } = renderHook((selection: ReturnType<typeof shellWith>) => usePaletteHostSync(shell, selection), {
      initialProps: shellWith(runTab("r1")),
    });
    expect(usePaletteHost.getState().host.selection).toMatchObject({ kind: "run", run: { id: "r1" } });

    rerender(shellWith(deployTab));
    expect(usePaletteHost.getState().host.selection).toMatchObject({ kind: "pipeline", pipeline: { id: "deploy" } });
    expect(useBugReport.getState().selection).toEqual({ runId: null, pipeline: "deploy" });
  });
});

describe("what a Retry from the command field reads (CORE-644)", () => {
  const laps = [
    { iter: 1, status: "running" },
    { iter: 2, status: "completed" },
  ];
  const run = (collection: boolean) =>
    ({
      ...runWith({}),
      collection_states: collection ? { fan: { region_id: "fan", total_items: 2, done: false, entry: "design", members: [] } } : {},
      nodes: { design: { node_id: "design", status: "running", iter: 2, iterations: laps } },
    }) as unknown as RunState;

  it("is the last item's status, the one it replays", () => {
    expect(select(run(true))).toMatchObject({ node: { status: "running", retryStatus: "completed" } });
  });

  it("is the node's own outside a collection", () => {
    expect(select(run(false))).toMatchObject({ node: { retryStatus: "running" } });
  });
});

describe("useSelectionMissingOutputs", () => {
  const node = (status: string, runStatus = "running"): PaletteSelection =>
    ({ kind: "node", run: { id: "r1", status: runStatus }, node: { id: "design", name: null, type: null, status, iter: 3 } }) as PaletteSelection;

  beforeEach(() => {
    fetchNodeIOMock.mockReset();
  });

  it("reads the node's outputs once, null until they arrive, then the missing ports", async () => {
    fetchNodeIOMock.mockResolvedValue({ inputs: [], outputs: [{ port: "out", missing: true }, { port: "final", missing: false }] });
    const { result } = renderHook(() => useSelectionMissingOutputs(node("running")));
    expect(result.current).toBeNull();
    await waitFor(() => expect(result.current).toEqual(["out"]));
    expect(fetchNodeIOMock).toHaveBeenCalledWith("r1", "design", 3);
  });

  it("reads them again while one is missing, until the agent writes it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      fetchNodeIOMock
        .mockResolvedValueOnce({ inputs: [], outputs: [{ port: "out", missing: true }] })
        .mockResolvedValue({ inputs: [], outputs: [{ port: "out", missing: false }] });
      const { result } = renderHook(() => useSelectionMissingOutputs(node("running")));
      await waitFor(() => expect(result.current).toEqual(["out"]));
      await vi.advanceTimersByTimeAsync(MISSING_REFRESH_MS);
      await waitFor(() => expect(result.current).toEqual([]));
      await vi.advanceTimersByTimeAsync(MISSING_REFRESH_MS * 3);
      // Nothing missing any more: no further read.
      expect(fetchNodeIOMock).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("reads nothing for a node Approve does not apply to, nor for a Run", () => {
    expect(renderHook(() => useSelectionMissingOutputs(node("completed"))).result.current).toEqual([]);
    expect(renderHook(() => useSelectionMissingOutputs(node("running", "paused"))).result.current).toEqual([]);
    expect(renderHook(() => useSelectionMissingOutputs(null)).result.current).toEqual([]);
    expect(fetchNodeIOMock).not.toHaveBeenCalled();
  });

  it("lets the daemon's guard speak when the read fails", async () => {
    let fail: (e: Error) => void = () => {};
    fetchNodeIOMock.mockImplementation(() => new Promise((_, reject) => (fail = reject)));
    const { result } = renderHook(() => useSelectionMissingOutputs(node("running")));
    expect(result.current).toBeNull();
    fail(new Error("down"));
    await waitFor(() => expect(result.current).toEqual([]));
  });
});

describe("the Bug report window's prefill", () => {
  it("is the selection's Run and Pipeline", () => {
    expect(bugReportPrefill(null)).toEqual({ runId: null, pipeline: null });
    expect(
      bugReportPrefill({ kind: "run", run: { id: "r1", name: null, pipeline: "ship", status: "failed", attributes: {} } }),
    ).toEqual({ runId: "r1", pipeline: "ship" });
    expect(bugReportPrefill(select(runWith({})))).toEqual({ runId: "r1", pipeline: null });
    expect(bugReportPrefill({ kind: "pipeline", pipeline: { id: "ship", name: "Ship", attributes: {} } })).toEqual({
      runId: null,
      pipeline: "ship",
    });
    expect(bugReportPrefill({ kind: "trigger", trigger: { pipeline_name: "ship" } } as PaletteSelection)).toEqual({
      runId: null,
      pipeline: "ship",
    });
  });
});
