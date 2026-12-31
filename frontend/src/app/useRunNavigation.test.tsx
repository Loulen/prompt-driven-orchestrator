// CORE-376 — a Run opens on its Nœud d'atterrissage: the node waiting for
// someone, else a failed one, else a running one, else the Run's panel; once,
// and never over a node the user selected.
import { act, renderHook } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunState } from "../shared/generated/RunState";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { outOfLaps } from "../pipeline/model/loopDecision.fixture";
import { useLinkedNodeSelection } from "./useRunLink";
import { useRunNavigation } from "./useRunNavigation";
import { useLandedNode } from "../run/store/landedNode";
import { fetchArchivedRuns } from "../run/api/runs";
import { resetArchivedRunRows } from "../run/store/runsList/archivedRunRows";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { fetchRunPipeline } from "../run/api/runPipeline";
import { useMountedPages } from "../platform/store/mountedPages";
import type { ListedPageMount } from "../platform/api/pages";

vi.mock("../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../run/api/runPipeline")>()),
  fetchRunPipeline: vi.fn(),
}));
vi.mock("../run/api/runs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../run/api/runs")>()),
  fetchArchivedRuns: vi.fn(),
}));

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

const LISTED = ["r1", "r2"].map((run_id) => ({ run_id }) as RunListEntry);

function setup(runs: RunListEntry[] = LISTED, selectRun: (runId: string | null) => void = () => {}) {
  const hook = renderHook(
    ({ selectedRun }: { selectedRun: RunState | null }) => {
      const [selectedRunId, setSelectedRunId] = useState<string | null>(null);
      const navigation = useRunNavigation({
        selectedRun,
        selectedRunId,
        runs,
        selectRun,
        setSelectedTriggerId: () => {},
        setSelectedRunId,
        setSelectedNodeId: () => {},
      });
      return { ...navigation, selectedRunId };
    },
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
    const { result, rerender } = setup([{ run_id: "run-1" } as RunListEntry]);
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

// CORE-706: its tab has only its pipeline's name to show until its row is read.
describe("the opening of a Run the list does not have (an archived one)", () => {
  type Page = Awaited<ReturnType<typeof fetchArchivedRuns>>;
  const opened = () => useEditStore.getState().openTabs.map((t) => t.runId ?? t.id);
  /** The answer of each read, by the id it asks for. */
  let answers: Map<string, { resolve: (page: Page) => void; reject: (cause: Error) => void }>;

  beforeEach(() => {
    resetArchivedRunRows();
    // The editor's own opening, which holds the center for the last one asked for.
    useEditStore.setState({ openRunPipeline: initial.openRunPipeline });
    vi.mocked(fetchRunPipeline).mockResolvedValue({ pipeline: { nodes: [], edges: [] }, prompts: {} } as never);
    answers = new Map();
    vi.mocked(fetchArchivedRuns).mockReset();
    vi.mocked(fetchArchivedRuns).mockImplementation(
      (query) =>
        new Promise((resolve, reject) => answers.set(new URLSearchParams(query).get("q")!, { resolve, reject })),
    );
  });
  const answer = (id: string) =>
    act(async () => answers.get(id)!.resolve({ runs: [{ run_id: id, name: id } as RunListEntry], total: 1 }));

  it("waits for its archived row, the Run selected meanwhile", async () => {
    const { result } = setup([]);
    await act(async () => void result.current.handleSelectRun("r1"));
    expect(opened()).toEqual([]);
    await answer("r1");
    expect(opened()).toEqual(["r1"]);
  });

  it("goes on when that read fails", async () => {
    const { result } = setup([]);
    await act(async () => void result.current.handleSelectRun("r1"));
    await act(async () => answers.get("r1")!.reject(new Error("unreachable")));
    expect(opened()).toEqual(["r1"]);
  });

  it("does not read a listed Run", async () => {
    const { result } = setup();
    await act(() => result.current.handleSelectRun("r1"));
    expect(opened()).toEqual(["r1"]);
    expect(fetchArchivedRuns).not.toHaveBeenCalled();
  });

  it("does not take the center back from a Run opened meanwhile", async () => {
    const { result } = setup(LISTED.slice(1));
    await act(async () => void result.current.handleSelectRun("r1"));
    await act(() => result.current.handleSelectRun("r2"));
    await answer("r1");
    expect(opened()).toEqual(["r2"]);
  });

  it("leaves the selection of a Run opened meanwhile alone (a link toward a node)", async () => {
    const { result } = setup(LISTED.slice(1));
    const select = renderHook(() => useLinkedNodeSelection(() => {})).result.current;
    await act(async () => void result.current.handleSelectRun("r1").then(() => select("x", null, "r1")));
    await act(() => result.current.handleSelectRun("r2"));
    await answer("r1");
    expect(selected()).toEqual({ kind: "none", id: null });

    act(() => select("x", null, "r2"));
    expect(selected()).toEqual({ kind: "node", id: "x" });
  });

  it("does not take the center back from a pipeline opened meanwhile", async () => {
    useEditStore.setState({ openTabs: [{ ...runTab("p"), id: "p", runId: undefined, scope: "instance" }] });
    const { result } = setup([]);
    await act(async () => void result.current.handleSelectRun("r1"));
    await act(() => useEditStore.getState().openPipeline("p"));
    await answer("r1");
    expect(opened()).toEqual(["p"]);
    expect(useEditStore.getState().activeTabId).toBe("p");
  });

  it("selects again the Run whose tab the user came back to", async () => {
    useEditStore.setState({ openTabs: [runTab("r2")], activeTabId: "__run__r2" });
    const selectRun = vi.fn();
    const { result } = setup([], selectRun);
    await act(async () => void result.current.handleSelectRun("r1"));
    act(() => useEditStore.getState().setActiveTab("__run__r2"));
    await answer("r1");
    expect(opened()).toEqual(["r2"]);
    expect(result.current.selectedRunId).toBe("r2");
    expect(selectRun).toHaveBeenLastCalledWith("r2");
  });

  it("leaves the selection to a Run still opening when it gives up", async () => {
    useEditStore.setState({ openTabs: [runTab("r2")], activeTabId: "__run__r2" });
    const { result } = setup([]);
    await act(async () => void result.current.handleSelectRun("r1"));
    await act(async () => void result.current.handleSelectRun("r3"));
    await answer("r1");
    expect(result.current.selectedRunId).toBe("r3");
    await answer("r3");
    expect(opened()).toEqual(["r2", "r3"]);
  });

  it("selects no node in the pipeline opened while the parent of a child Run loads", async () => {
    useEditStore.setState({
      openTabs: [runTab("child"), { ...runTab("p"), id: "p", runId: undefined, scope: "instance" }],
      activeTabId: "__run__child",
      selection: { kind: "node", id: "orch" },
    });
    const { result, rerender } = setup([]);
    rerender({ selectedRun: run("parent", { orch: "running" }) });
    await act(() => result.current.handleOpenChildRun("child"));
    await act(async () => void result.current.handleBackToOrchestrator());
    await act(() => useEditStore.getState().openPipeline("p"));
    await answer("parent");
    expect(useEditStore.getState().activeTabId).toBe("p");
    expect(selected()).toEqual({ kind: "none", id: null });
    expect(result.current.landOnOrchestration).toBeNull();
  });

  it("does not take the center back from a mounted page opened meanwhile", async () => {
    const { result } = setup([]);
    await act(async () => void result.current.handleSelectRun("r1"));
    act(() => useMountedPages.getState().openPage({ name: "page" } as ListedPageMount));
    await answer("r1");
    expect(opened()).toEqual([]);
    act(() => useMountedPages.getState().reset());
  });
});

describe("the way back to the parent of a child Run", () => {
  const pipelineTab = { ...runTab("p"), id: "p", runId: undefined, scope: "instance" } as OpenPipeline;

  async function openChild() {
    useEditStore.setState({
      openTabs: [pipelineTab, runTab("parent")],
      activeTabId: "__run__parent",
      selection: { kind: "node", id: "orch" },
    });
    const hook = setup();
    hook.rerender({ selectedRun: run("parent", { orch: "running" }) });
    await act(() => hook.result.current.handleOpenChildRun("child"));
    return hook.result;
  }

  it("shows over the child Run only (CORE-706)", async () => {
    const result = await openChild();
    expect(result.current.orchestratorReturn).toMatchObject({ parentRunId: "parent", childRunId: "child" });
    act(() => useEditStore.getState().setActiveTab("p"));
    expect(result.current.orchestratorReturn).toBeNull();
    act(() => useEditStore.getState().setActiveTab("__run__child"));
    expect(result.current.orchestratorReturn).toMatchObject({ childRunId: "child" });
  });

  it("is the last child's when a first one, given up, answers after it", async () => {
    const result = await openChild();
    let answer!: () => void;
    act(() =>
      useEditStore.setState({
        selection: { kind: "node", id: "orch" },
        openRunPipeline: vi.fn((id: string) =>
          id === "slow" ? new Promise<void>((resolve) => (answer = resolve)) : openRunPipeline(id),
        ),
      }),
    );
    const openChildRun = result.current.handleOpenChildRun;
    await act(async () => void openChildRun("slow"));
    await act(() => openChildRun("child"));
    await act(async () => answer());
    expect(result.current.orchestratorReturn).toMatchObject({ childRunId: "child" });
  });
});
