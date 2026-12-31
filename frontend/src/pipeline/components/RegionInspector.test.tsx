import { act, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { describe, it, expect, beforeEach, vi } from "vitest";
import RegionInspector from "./RegionInspector";
import { useEditStore } from "../store/editStore";
import { loopPipeline, onLap2, outOfLaps } from "../model/loopDecision.fixture";
import type { LoopRegion } from "../../shared/generated/LoopRegion";
import type { EditorNodeDef, EditorPipelineDef } from "../model/pipeline";
import type { RunState } from "../../shared/generated/RunState";

// The catalogue says which harness PDO can read the cost of: `opencode` cannot.
vi.mock("../../harness/api/catalog", () => ({
  fetchHarnessCatalog: vi.fn().mockResolvedValue({
    builtin: [
      { name: "claude", installed: true, models: [], modelContexts: {}, efforts: [], hasEffort: true, version: null, canCost: true },
      { name: "opencode", installed: true, models: [], modelContexts: {}, efforts: [], hasEffort: false, version: null, canCost: false },
    ],
    descriptors: [],
  }),
}));

function makeNode(id: string, name: string): EditorNodeDef {
  return {
    id,
    name,
    type: "agent",
    inputs: [],
    outputs: [{ name: "out" }],
    interactive: false,
  };
}

function makePipeline(loops: LoopRegion[]): EditorPipelineDef {
  return {
    name: "test-pipeline",
    variables: {},
    nodes: [makeNode("impl", "implementer"), makeNode("rev", "reviewer")],
    edges: [],
    loops,
  };
}

function selectRegion(loops: LoopRegion[], regionId: string) {
  useEditStore.setState({
    openTabs: [
      {
        id: "tab1",
        scope: "repo",
        pipeline: makePipeline(loops),
        prompts: {},
        diagnostics: [],
        dirty: false,
        externalDirty: false,
      },
    ],
    activeTabId: "tab1",
    selection: { kind: "region", id: null, regionId },
  });
}

const reviewLoop: LoopRegion = {
  id: "review_loop",
  kind: "bounded",
  members: ["impl", "rev"],
  max_iter: 3,
};

describe("RegionInspector (#150)", () => {
  beforeEach(() => {
    useEditStore.setState({
      openTabs: [],
      activeTabId: null,
      selection: { kind: "none", id: null },
    });
  });

  it("renders nothing when the selection is not a region", () => {
    useEditStore.setState({
      openTabs: [
        {
          id: "tab1",
          scope: "repo",
          pipeline: makePipeline([reviewLoop]),
          prompts: {},
          diagnostics: [],
          dirty: false,
          externalDirty: false,
        },
      ],
      activeTabId: "tab1",
      selection: { kind: "none", id: null },
    });
    const { container } = render(<RegionInspector />);
    expect(container.firstChild).toBeNull();
  });

  it("shows the selected region's id and members", () => {
    selectRegion([reviewLoop], "review_loop");
    render(<RegionInspector />);
    expect(screen.getByText("review_loop")).toBeInTheDocument();
    // Member node names are listed.
    expect(screen.getByText(/implementer/)).toBeInTheDocument();
    expect(screen.getByText(/reviewer/)).toBeInTheDocument();
  });

  it("exposes max_iter in an editable field seeded with the current bound", () => {
    selectRegion([reviewLoop], "review_loop");
    render(<RegionInspector />);
    const input = screen.getByTestId("region-max-iter");
    expect(input).toHaveValue(3);
  });

  it("commits a new max_iter to the region via updateRegion", () => {
    selectRegion([reviewLoop], "review_loop");
    render(<RegionInspector />);
    const input = screen.getByTestId("region-max-iter");
    fireEvent.change(input, { target: { value: "8" } });
    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops!.find((r) => r.id === "review_loop")!.max_iter).toBe(8);
  });
});

function regionOf(): LoopRegion | undefined {
  return useEditStore.getState().openTabs[0].pipeline.loops!.find((r) => r.id === "review_loop");
}

function runWith(over: Partial<RunState> = {}): RunState {
  return {
    run_id: "run-1",
    pipeline_name: "p",
    status: "running",
    input: null,
    started_at: null,
    completed_at: null,
    loop_states: {},
    foreach_states: {},
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    edges: [],
    node_defs: [],
    nodes: {
      impl: { node_id: "impl", status: "completed", iter: 4, started_at: null, completed_at: null, failure_reason: null, iterations: [], frontmatter_retries: 0 },
      rev: { node_id: "rev", status: "completed", iter: 4, started_at: null, completed_at: null, failure_reason: null, iterations: [], frontmatter_retries: 0 },
    },
    ...over,
  } as unknown as RunState;
}

describe("RegionInspector — Plafond de coût", () => {
  beforeEach(() => {
    useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
  });

  it("sets a positive cap, and removes it with ✕", () => {
    selectRegion([reviewLoop], "review_loop");
    render(<RegionInspector />);
    const input = screen.getByTestId("region-max-cost");
    expect(input).toHaveAttribute("placeholder", "no cap");
    fireEvent.change(input, { target: { value: "5" } });
    expect(regionOf()!.max_cost_usd).toBe(5);
    fireEvent.click(screen.getByTestId("region-max-cost-clear"));
    expect(regionOf()!.max_cost_usd).toBeNull();
    expect(input).toHaveValue("");
  });

  it("refuses 0 and a non-number with a reason, and never writes them", () => {
    selectRegion([{ ...reviewLoop, max_cost_usd: 2 }], "review_loop");
    render(<RegionInspector />);
    const input = screen.getByTestId("region-max-cost");
    fireEvent.change(input, { target: { value: "0" } });
    expect(screen.getByRole("alert")).toHaveTextContent("Must be above 0");
    expect(regionOf()!.max_cost_usd).toBe(2);
    fireEvent.change(input, { target: { value: "five" } });
    expect(screen.getByRole("alert")).toHaveTextContent("A number or a $var");
    expect(regionOf()!.max_cost_usd).toBe(2);
    fireEvent.change(input, { target: { value: "0.5" } });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(regionOf()!.max_cost_usd).toBe(0.5);
  });

  it("accepts a declared $var, and refuses an unknown one", () => {
    selectRegion([reviewLoop], "review_loop");
    const tab = useEditStore.getState().openTabs[0];
    useEditStore.setState({
      openTabs: [{ ...tab, pipeline: { ...tab.pipeline, variables: { budget: { type: "float", default: 2 } } } }],
    });
    render(<RegionInspector />);
    fireEvent.change(screen.getByTestId("region-max-cost"), { target: { value: "$nope" } });
    expect(screen.getByRole("alert")).toHaveTextContent("No such variable");
    expect(regionOf()!.max_cost_usd).toBeUndefined();
    fireEvent.change(screen.getByTestId("region-max-cost"), { target: { value: "$budget" } });
    expect(regionOf()!.max_cost_usd).toBe("$budget");
  });

  it("shows the value the Run was launched with for a $var cap", () => {
    selectRegion([{ ...reviewLoop, max_cost_usd: "$budget" }], "review_loop");
    const tab = useEditStore.getState().openTabs[0];
    useEditStore.setState({
      openTabs: [{ ...tab, pipeline: { ...tab.pipeline, variables: { budget: { type: "float", default: 0.5 } } } }],
    });
    render(<RegionInspector runState={runWith({ variables: { budget: 10 } })} />);
    expect(screen.getByText(/≤ \$10/)).toBeInTheDocument();
  });

  it("forgets a refused draft when another region is selected", () => {
    const other: LoopRegion = { id: "other_loop", kind: "bounded", members: ["impl"], max_iter: 2, max_cost_usd: 3 };
    selectRegion([reviewLoop, other], "review_loop");
    render(<RegionInspector />);
    fireEvent.change(screen.getByTestId("region-max-cost"), { target: { value: "0" } });
    expect(screen.getByRole("alert")).toBeInTheDocument();
    act(() => useEditStore.setState({ selection: { kind: "region", id: null, regionId: "other_loop" } }));
    expect(screen.getByTestId("region-max-cost")).toHaveValue("3");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("has no cost cap on a collection, and says why", () => {
    selectRegion([{ id: "review_loop", kind: "collection", members: ["impl"], over: "items" }], "review_loop");
    render(<RegionInspector />);
    expect(screen.queryByTestId("region-max-cost")).toBeNull();
    expect(screen.getByTestId("region-cap-collection")).toHaveTextContent("cost caps apply to bounded loops only");
  });

  it("warns that a member with no cost source may overshoot the cap", async () => {
    selectRegion([{ ...reviewLoop, max_cost_usd: 5 }], "review_loop");
    const tab = useEditStore.getState().openTabs[0];
    tab.pipeline.nodes[1] = { ...tab.pipeline.nodes[1], pin_harness: "opencode" };
    useEditStore.setState({ openTabs: [{ ...tab }] });
    render(<RegionInspector />);
    await waitFor(() => expect(screen.getByTestId("region-cap-overshoot")).toHaveTextContent("Cap may be overshot"));
    expect(screen.getByTestId("region-cap-overshoot")).toHaveTextContent("reviewer");
    expect(screen.getByTestId("region-member-no-cost")).toHaveTextContent("no cost source");
  });

  it("shows the loop cost against its cap on a Run, amber from 80 %", () => {
    selectRegion([{ ...reviewLoop, max_iter: 5, max_cost_usd: 5 }], "review_loop");
    const run = runWith({
      loop_costs: {
        review_loop: {
          usd: 4.2, estimated: true, partial: false, executions: 8, readable_executions: 8, cap_usd: 5,
          members: [
            { node_id: "impl", usd: 3.1, estimated: true, partial: false, executions: 4 },
            { node_id: "rev", usd: 1.1, estimated: true, partial: false, executions: 4 },
          ],
        },
      },
    });
    render(<RegionInspector runState={run} locked />);
    const section = screen.getByTestId("region-loop-cost");
    expect(section).toHaveTextContent("~$4.20 / $5");
    expect(section).toHaveTextContent("84 % of cap · laps 1–4");
    expect(section.querySelector("[data-warn]")).not.toBeNull();
    expect(screen.getAllByTestId("region-member-cost").map((e) => e.textContent)).toEqual(["~$3.10", "~$1.10"]);
    expect(screen.getByTestId("region-followed-note")).toHaveTextContent("Edit for this run");
  });

  it("reads the lap against the bound a Retry upstream raised, the declared one beside it (CORE-681)", () => {
    selectRegion([reviewLoop], "review_loop");
    const run = runWith({
      loop_states: { review_loop: { loop_node_id: "review_loop", current_iter: 4, max_iter: 6, break_received: false, done: false } },
      region_max_iter_overrides: { review_loop: 6 },
    });
    render(<RegionInspector runState={run} locked />);
    expect(screen.getByText(/lap 4\/6/)).toBeInTheDocument();
    expect(screen.getByText(/max 6 \(declared 3\)/)).toBeInTheDocument();
    // The field still edits the declared bound.
    expect(screen.getByTestId("region-max-iter")).toHaveValue(3);
  });

  it("shows no Loop cost section off a Run", () => {
    selectRegion([{ ...reviewLoop, max_cost_usd: 5 }], "review_loop");
    render(<RegionInspector />);
    expect(screen.queryByTestId("region-loop-cost")).toBeNull();
  });
});

vi.mock("../../run/api/commands", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  endRegion: vi.fn().mockResolvedValue(undefined),
}));

describe("RegionInspector — the cost cap edited for this run", () => {
  const capped: LoopRegion = { ...reviewLoop, max_iter: 5, max_cost_usd: 5 };
  const spent = (cap_usd?: number) => ({
    review_loop: {
      usd: 5.12, estimated: true, partial: false, executions: 8, readable_executions: 8, cap_usd,
      members: [],
      unpriced_models: [],
      unavailable_reasons: [],
    },
  });
  const parked = (over: Partial<RunState> = {}) =>
    runWith({
      status: "awaiting_user",
      awaiting_reason_code: "region_budget_exhausted",
      awaiting_region_id: "review_loop",
      loop_costs: spent(5),
      ...over,
    } as Partial<RunState>);

  function selectOnRun(region: LoopRegion, focus = false) {
    selectRegion([region], "review_loop");
    useEditStore.setState({
      selection: { kind: "region", id: null, regionId: "review_loop", ...(focus ? { focusField: "max_cost_usd" as const } : {}) },
    });
  }

  beforeEach(() => {
    useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
  });

  it("wears the amber outline and « Editing for this run », and says how to go on once the budget is reached", () => {
    selectOnRun(capped);
    render(<RegionInspector runState={parked()} />);
    expect(screen.getByTestId("region-inspector")).toHaveAttribute("data-run-edit");
    expect(screen.getByTestId("region-run-editing")).toHaveTextContent("Editing for this run");
    expect(screen.getByTestId("region-budget-reached-note")).toHaveTextContent(
      "Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
    );
    expect(screen.getByTestId("region-run-edit-note")).toHaveTextContent(
      "Applies live. Saving resumes the Run at the next lap.",
    );
    // The cap the Run applies, under the spend, is not « below the spend »: no edit yet.
    expect(screen.queryByTestId("region-cost-below-spent")).toBeNull();
  });

  it("ends the region from the bottom of the inspector", async () => {
    const { endRegion } = await import("../../run/api/commands");
    selectOnRun(capped);
    render(<RegionInspector runState={parked()} />);
    fireEvent.click(screen.getByTestId("region-end-region"));
    expect(endRegion).toHaveBeenCalledWith("run-1", "review_loop");
  });

  it("reads the cap being typed in the header and Loop cost, before Save", () => {
    selectOnRun(capped);
    render(<RegionInspector runState={parked()} />);
    fireEvent.change(screen.getByTestId("region-max-cost"), { target: { value: "8" } });
    expect(screen.getByText(/max 5 · ≤ \$8/)).toBeInTheDocument();
    expect(screen.getByTestId("region-loop-cost")).toHaveTextContent("~$5.12 / $8");
    expect(screen.getByTestId("region-run-edit-note")).toHaveTextContent("Saving resumes the Run at the next lap.");
    // Raised: the « budget reached » way out is no longer what to do.
    expect(screen.queryByTestId("region-budget-reached-note")).toBeNull();
    expect(screen.queryByTestId("region-end-region")).toBeNull();
  });

  it("says in amber that a cap typed under the spend stops the loop at the next re-entry", () => {
    selectOnRun({ ...capped, max_cost_usd: 10 });
    render(<RegionInspector runState={runWith({ loop_costs: spent(10) })} />);
    expect(screen.getByTestId("region-run-edit-note")).toHaveTextContent(
      "Applies live. A cap under the spend stops the loop at its next re-entry; the lap in progress always finishes.",
    );
    fireEvent.change(screen.getByTestId("region-max-cost"), { target: { value: "4" } });
    expect(screen.getByTestId("region-cost-below-spent")).toHaveTextContent(
      "Below the ~$5.12 already spent: the loop will stop at the next re-entry.",
    );
    expect(screen.queryByTestId("region-run-edit-note")).toBeNull();
    expect(screen.queryByTestId("region-budget-reached-note")).toBeNull();
  });

  it("focuses max_cost_usd when raise cap opened it, once editable", () => {
    selectOnRun(capped, true);
    const { rerender } = render(<RegionInspector runState={parked()} locked />);
    expect(screen.getByTestId("region-max-cost")).not.toHaveFocus();
    expect(screen.queryByTestId("region-run-editing")).toBeNull();
    rerender(<RegionInspector runState={parked()} />);
    expect(screen.getByTestId("region-max-cost")).toHaveFocus();
  });

  it("reads the Run's live override in the header while the Run is followed", () => {
    selectOnRun(capped);
    render(<RegionInspector runState={parked({ region_max_cost_overrides: { review_loop: 4 }, loop_costs: undefined })} locked />);
    expect(screen.getByText(/max 5 · ≤ \$4/)).toBeInTheDocument();
    expect(screen.queryByTestId("region-budget-reached-note")).toBeNull();
    expect(screen.queryByTestId("region-end-region")).toBeNull();
  });

  it("shows the amount a $var cap resolves to in the field, the YAML keeping the expression until retyped", () => {
    selectOnRun({ ...capped, max_cost_usd: "$budget" }, true);
    const tab = useEditStore.getState().openTabs[0];
    useEditStore.setState({
      openTabs: [{ ...tab, pipeline: { ...tab.pipeline, variables: { budget: { type: "float", default: 2 } } } }],
    });
    render(<RegionInspector runState={parked({ variables: { budget: 5 } })} />);
    const input = screen.getByTestId("region-max-cost");
    expect(input).toHaveValue("5");
    expect(input).toHaveAttribute("title", "$budget = 5");
    expect(input).toHaveFocus();
    expect(regionOf()!.max_cost_usd).toBe("$budget");
    // Not a change: the Run still waits « budget reached ».
    expect(screen.getByTestId("region-budget-reached-note")).toBeInTheDocument();
    fireEvent.change(input, { target: { value: "8" } });
    expect(regionOf()!.max_cost_usd).toBe(8);
    expect(input).toHaveValue("8");
  });
});

describe("RegionInspector — a $var bound on a Run (CORE-624)", () => {
  const varLoop: LoopRegion = { ...reviewLoop, max_iter: "$max_iter" };

  function selectVarLoop() {
    selectRegion([varLoop], "review_loop");
    const tab = useEditStore.getState().openTabs[0];
    useEditStore.setState({
      openTabs: [{ ...tab, pipeline: { ...tab.pipeline, variables: { max_iter: { type: "int", default: 5 } } } }],
    });
  }

  beforeEach(() => {
    useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
  });

  it("reads the lap and the bound as the value the Run applies, the field keeping the YAML", () => {
    selectVarLoop();
    render(<RegionInspector runState={runWith()} locked />);
    expect(screen.getByText(/lap 4\/5/)).toBeInTheDocument();
    expect(screen.getByText(/review_loop · max 5/)).toBeInTheDocument();
    expect(screen.getByTestId("region-max-iter")).toHaveValue("$max_iter");
  });

  it("reads the launch value, then the live override", () => {
    selectVarLoop();
    const { rerender } = render(<RegionInspector runState={runWith({ variables: { max_iter: 3 } })} locked />);
    expect(screen.getByText(/review_loop · max 3/)).toBeInTheDocument();
    rerender(<RegionInspector runState={runWith({ variables: { max_iter: 3 }, region_max_iter_overrides: { review_loop: 8 } })} locked />);
    expect(screen.getByText(/lap 4\/8/)).toBeInTheDocument();
  });

  it("keeps the variable's name off a Run", () => {
    selectVarLoop();
    render(<RegionInspector runState={null} />);
    expect(screen.getByText(/review_loop · max \$max_iter/)).toBeInTheDocument();
  });
});

describe("RegionInspector — the laps of a loop on a Run (CORE-753)", () => {
  function selectLoop(maxIter = 5, dirty = false) {
    selectRegion([], "review-loop");
    const tab = useEditStore.getState().openTabs[0];
    useEditStore.setState({ openTabs: [{ ...tab, dirty, pipeline: loopPipeline(["ship"], maxIter) }] });
  }

  it("says the lap it is on and takes laps from the first one, on a followed Run too", () => {
    selectLoop();
    render(<RegionInspector runState={onLap2()} locked />);
    expect(screen.getByTestId("region-laps-count")).toHaveTextContent("2 of 5");
    expect(screen.queryByTestId("loop-continue")).toBeNull();
    // Its bounds are locked, not the laps.
    expect(screen.getByTestId("region-max-iter")).toBeDisabled();
    expect(screen.getByTestId("loop-add-laps")).toBeEnabled();
    fireEvent.click(screen.getByTestId("loop-add-laps"));
    fireEvent.change(screen.getByTestId("add-laps-input"), { target: { value: "2" } });
    expect(screen.getByTestId("add-laps-reach")).toHaveTextContent("On lap 2, up to lap 7");
  });

  it("offers the three choices once the Run waits for it", () => {
    selectLoop();
    render(<RegionInspector runState={outOfLaps()} locked />);
    const laps = within(screen.getByTestId("region-laps"));
    expect(laps.getAllByRole("button").map((b) => b.textContent)).toEqual(["Add laps…", "Continue to Ship", "Cancel run"]);
  });

  it("greys « Add laps… » on a loop closed while a member still works", () => {
    selectLoop();
    const run = onLap2();
    run.loop_states["review-loop"]!.done = true;
    render(<RegionInspector runState={run} locked />);
    expect(screen.getByTestId("loop-add-laps")).toHaveAttribute("aria-disabled", "true");
  });

  it("has no laps to give before the first one, on a finished Run or off a Run", () => {
    selectLoop();
    for (const run of [onLap2({ nodes: {}, loop_states: {} }), onLap2({ status: "completed" }), onLap2({ status: "archived" }), null]) {
      const { unmount } = render(<RegionInspector runState={run} locked={run !== null} />);
      expect(screen.queryByTestId("region-laps")).toBeNull();
      unmount();
    }
  });

  it("says, while the Run is edited, the number it applies when it is not the one written", () => {
    selectLoop(2, true);
    const { rerender } = render(<RegionInspector runState={outOfLaps({ region_max_iter_overrides: { "review-loop": 5 } })} />);
    expect(screen.getByTestId("region-applied-laps")).toHaveTextContent("The Run applies max 5");
    expect(screen.getByTestId("region-laps-count")).toHaveTextContent("5 of 5");
    rerender(<RegionInspector runState={outOfLaps()} />);
    expect(screen.queryByTestId("region-applied-laps")).toBeNull();
  });
});
