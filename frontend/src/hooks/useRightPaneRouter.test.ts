import { act, renderHook } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import { useRightPaneRouter } from "./useRightPaneRouter";
import type { RightPaneRouterArgs } from "./useRightPaneRouter";
import { useEditStore } from "../pipeline/store/editStore";
import { useMountedPages } from "../platform/store/mountedPages";
import type { ListedPageMount } from "../platform/api/pages";
import type { Selection } from "../pipeline/store/editState";
import type { Trigger } from "../shared/generated/Trigger";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { RunState } from "../shared/generated/RunState";

const askTabAgain = () => useEditStore.setState((s) => ({ frontAsked: s.frontAsked + 1 }));
const askPage = () => useMountedPages.getState().openPage({ name: "page" } as ListedPageMount);

const NO_SEL: Selection = { kind: "none", id: null };
const nodeSel = (id: string): Selection => ({ kind: "node", id });

function trigger(id: string, pipeline_id: string): Trigger {
  return { id, pipeline_id } as unknown as Trigger;
}

function pipeline(
  id: string,
  prompt_required?: boolean,
): PipelineListEntry {
  return { id, prompt_required } as unknown as PipelineListEntry;
}

function makeRun(over: Partial<RunState>): RunState {
  return {
    run_id: "r1",
    status: "running",
    nodes: {},
    node_defs: [],
    ...over,
  } as unknown as RunState;
}

function baseArgs(over: Partial<RightPaneRouterArgs> = {}): RightPaneRouterArgs {
  return {
    selection: NO_SEL,
    editActiveTabId: null,
    hasEditTab: false,
    selectedTriggerId: null,
    setSelectedTriggerId: vi.fn(),
    triggerOpenedTabId: null,
    infoPanelOpen: false,
    setInfoPanelOpen: vi.fn(),
    triggers: [],
    pipelines: [],
    selectedRun: null,
    ...over,
  };
}

describe("useRightPaneRouter — pane-owner precedence (#247)", () => {
  it("info wins over everything", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          infoPanelOpen: true,
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          hasEditTab: true,
        }),
      ),
    );
    expect(result.current.paneOwner).toBe("info");
  });

  it("a selected Trigger wins over a persistent edit tab (#247)", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          hasEditTab: true,
        }),
      ),
    );
    expect(result.current.paneOwner).toBe("trigger");
    expect(result.current.selectedTrigger?.id).toBe("t1");
  });

  it("editTab when an edit tab is open and no trigger/info", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(baseArgs({ hasEditTab: true })),
    );
    expect(result.current.paneOwner).toBe("editTab");
  });

  it("selectedNode is the legacy fallback", () => {
    const { result } = renderHook(() => useRightPaneRouter(baseArgs()));
    expect(result.current.paneOwner).toBe("selectedNode");
  });

  it("a deleted Trigger resolves to null and yields no phantom trigger pane", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({ selectedTriggerId: "gone", triggers: [], hasEditTab: true }),
      ),
    );
    expect(result.current.selectedTrigger).toBeNull();
    expect(result.current.paneOwner).toBe("editTab");
  });
});

describe("useRightPaneRouter — #320 canvas-reclaim reconciliation", () => {
  it("a genuine canvas selection clears the selected Trigger", () => {
    const setSelectedTriggerId = vi.fn();
    const { rerender } = renderHook(
      (args: RightPaneRouterArgs) => useRightPaneRouter(args),
      {
        initialProps: baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          selection: NO_SEL,
          editActiveTabId: "p1",
          triggerOpenedTabId: "p1",
          setSelectedTriggerId,
        }),
      },
    );
    // Focus a node on the trigger's own tab: selectionKind !== "none" ⇒ reclaim.
    rerender(
      baseArgs({
        selectedTriggerId: "t1",
        triggers: [trigger("t1", "p1")],
        selection: nodeSel("n1"),
        editActiveTabId: "p1",
        triggerOpenedTabId: "p1",
        setSelectedTriggerId,
      }),
    );
    expect(setSelectedTriggerId).toHaveBeenCalledTimes(1);
    expect(setSelectedTriggerId).toHaveBeenCalledWith(null);
  });

  // CORE-706: its Pipeline still loading, the tab in front does not change.
  it.each([
    ["gives the pane back to the tab in front, asked for again", "other", askTabAgain, 1],
    ["leaves the Trigger for a mounted page opened over another tab", "other", askPage, 1],
    ["keeps the Trigger on its own tab asked for again", "p1", askTabAgain, 0],
  ])("%s", (_what, editActiveTabId, ask, cleared) => {
    const setSelectedTriggerId = vi.fn();
    const args = baseArgs({
      selectedTriggerId: "t1",
      triggers: [trigger("t1", "p1")],
      selection: nodeSel("n1"),
      editActiveTabId,
      triggerOpenedTabId: "p1",
      setSelectedTriggerId,
    });
    renderHook(() => useRightPaneRouter(args));
    expect(setSelectedTriggerId).not.toHaveBeenCalled();
    act(ask);
    expect(setSelectedTriggerId).toHaveBeenCalledTimes(cleared);
  });

  it("the Trigger's OWN openPipeline landing does NOT clear it (#320)", () => {
    const setSelectedTriggerId = vi.fn();
    const { rerender } = renderHook(
      (args: RightPaneRouterArgs) => useRightPaneRouter(args),
      {
        initialProps: baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          selection: NO_SEL,
          editActiveTabId: null,
          triggerOpenedTabId: null,
          setSelectedTriggerId,
        }),
      },
    );
    // The trigger opens its pipeline: active tab becomes p1, nothing selected.
    rerender(
      baseArgs({
        selectedTriggerId: "t1",
        triggers: [trigger("t1", "p1")],
        selection: NO_SEL,
        editActiveTabId: "p1",
        triggerOpenedTabId: "p1",
        setSelectedTriggerId,
      }),
    );
    expect(setSelectedTriggerId).not.toHaveBeenCalled();
  });
});

describe("useRightPaneRouter — #385 info auto-close reconciliation", () => {
  it("closes the info overlay when the active tab changes", () => {
    const setInfoPanelOpen = vi.fn();
    const { rerender } = renderHook(
      (args: RightPaneRouterArgs) => useRightPaneRouter(args),
      {
        initialProps: baseArgs({
          infoPanelOpen: true,
          editActiveTabId: "p1",
          setInfoPanelOpen,
        }),
      },
    );
    rerender(
      baseArgs({
        infoPanelOpen: true,
        editActiveTabId: "p2",
        setInfoPanelOpen,
      }),
    );
    expect(setInfoPanelOpen).toHaveBeenCalledTimes(1);
    expect(setInfoPanelOpen).toHaveBeenCalledWith(false);
  });

  it("keeps the info overlay open while the active tab is unchanged", () => {
    const setInfoPanelOpen = vi.fn();
    const { rerender } = renderHook(
      (args: RightPaneRouterArgs) => useRightPaneRouter(args),
      {
        initialProps: baseArgs({
          infoPanelOpen: true,
          editActiveTabId: "p1",
          setInfoPanelOpen,
        }),
      },
    );
    rerender(
      baseArgs({
        infoPanelOpen: true,
        editActiveTabId: "p1",
        setInfoPanelOpen,
      }),
    );
    expect(setInfoPanelOpen).not.toHaveBeenCalled();
  });
});

describe("useRightPaneRouter — rekey keeps Pipeline info open (#948)", () => {
  it("does not close the info overlay when a renaming Save rekeys the active tab", () => {
    const setInfoPanelOpen = vi.fn();
    const { rerender } = renderHook(
      (args: RightPaneRouterArgs) => useRightPaneRouter(args),
      { initialProps: baseArgs({ infoPanelOpen: true, editActiveTabId: "demo", setInfoPanelOpen }) },
    );
    rerender(
      baseArgs({
        infoPanelOpen: true,
        editActiveTabId: "renamed",
        tabRekey: { from: "demo", to: "renamed" },
        setInfoPanelOpen,
      }),
    );
    expect(setInfoPanelOpen).not.toHaveBeenCalled();
  });
});

describe("useRightPaneRouter — triggerPromptRequired (#351)", () => {
  it("defaults to true when the flag is absent", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          pipelines: [pipeline("p1")],
        }),
      ),
    );
    expect(result.current.triggerPromptRequired).toBe(true);
  });

  it("is false when the pipeline sets prompt_required = false", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          pipelines: [pipeline("p1", false)],
        }),
      ),
    );
    expect(result.current.triggerPromptRequired).toBe(false);
  });

  it("is false when the pipeline can't be found (dangling reference)", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selectedTriggerId: "t1",
          triggers: [trigger("t1", "p1")],
          pipelines: [],
        }),
      ),
    );
    expect(result.current.triggerPromptRequired).toBe(false);
  });
});

describe("useRightPaneRouter — runNode synthesis (#204)", () => {
  it("returns the existing NodeState when the run already tracks the node", () => {
    const existing = { node_id: "n1", status: "running" } as never;
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selection: nodeSel("n1"),
          selectedRun: makeRun({ nodes: { n1: existing } }),
        }),
      ),
    );
    expect(result.current.runNode).toBe(existing);
  });

  it("synthesizes a pending node on a live run for an unscheduled node", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selection: nodeSel("n2"),
          selectedRun: makeRun({
            status: "running",
            nodes: {},
            node_defs: [{ id: "n2", node_type: "agent" }] as never,
          }),
        }),
      ),
    );
    expect(result.current.runNode).toMatchObject({
      node_id: "n2",
      status: "pending",
    });
  });

  it("returns null on a terminal run", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selection: nodeSel("n2"),
          selectedRun: makeRun({
            status: "completed",
            nodes: {},
            node_defs: [{ id: "n2", node_type: "agent" }] as never,
          }),
        }),
      ),
    );
    expect(result.current.runNode).toBeNull();
  });

  it("returns null for start/end pseudo-nodes", () => {
    const { result } = renderHook(() =>
      useRightPaneRouter(
        baseArgs({
          selection: nodeSel("start"),
          selectedRun: makeRun({
            status: "running",
            nodes: {},
            node_defs: [{ id: "start", node_type: "start" }] as never,
          }),
        }),
      ),
    );
    expect(result.current.runNode).toBeNull();
  });
});

describe("useRightPaneRouter — collapsed right pane (#949)", () => {
  const collapsed = (over: Partial<RightPaneRouterArgs>) =>
    renderHook(() => useRightPaneRouter(baseArgs(over))).result.current.collapsed;

  it("collapses on the home screen", () => {
    expect(collapsed({})).toBe(true);
  });

  it("collapses on a template tab with nothing selected and info closed", () => {
    expect(collapsed({ hasEditTab: true, editActiveTabId: "p1" })).toBe(true);
  });

  it("opens for Pipeline info and for a node selection on a template", () => {
    expect(
      collapsed({ hasEditTab: true, editActiveTabId: "p1", infoPanelOpen: true }),
    ).toBe(false);
    expect(
      collapsed({ hasEditTab: true, editActiveTabId: "p1", selection: nodeSel("n1") }),
    ).toBe(false);
  });

  it("opens for a selected Trigger", () => {
    expect(
      collapsed({ selectedTriggerId: "t1", triggers: [trigger("t1", "p1")] }),
    ).toBe(false);
  });

  it("keeps the Run panel on a Run tab with an empty selection", () => {
    expect(
      collapsed({
        hasEditTab: true,
        editActiveTabId: "r1",
        isRunTab: true,
        selectedRun: makeRun({}),
      }),
    ).toBe(false);
  });

  it("keeps the no-tab path open for an archived Run or a selected run node", () => {
    expect(collapsed({ selectedRun: makeRun({ status: "archived" }) })).toBe(false);
    expect(
      collapsed({
        selectedRun: makeRun({ nodes: { n1: {} as never } }),
        selectedNodeId: "n1",
      }),
    ).toBe(false);
    expect(collapsed({ selectedRun: makeRun({}) })).toBe(true);
  });
});
