import { afterEach, describe, expect, it } from "vitest";
import { useEditStore } from "../../pipeline/store/editStore";
import type { OpenPipeline } from "../../pipeline/store/editState";
import { chosenNode, useLandedNode } from "./landedNode";

const initial = useEditStore.getState();

function runTab(runId: string): OpenPipeline {
  return { id: `__run__${runId}`, scope: "run", runId, pipeline: { nodes: [], edges: [] } } as unknown as OpenPipeline;
}

function onRunTab(runId: string, nodeId: string) {
  useEditStore.setState({
    openTabs: [runTab("r1"), runTab("r2")],
    activeTabId: `__run__${runId}`,
    selection: { kind: "node", id: nodeId },
  });
}

afterEach(() => {
  useEditStore.setState(initial, true);
  useLandedNode.getState().forget();
});

describe("chosenNode (CORE-489)", () => {
  it("reads the node the app selected by itself as no node named", () => {
    expect(chosenNode("r1", "a", { r1: "a" })).toBeNull();
  });

  it("keeps a node a person chose, another Run's landing, or no landing", () => {
    expect(chosenNode("r1", "b", { r1: "a" })).toBe("b");
    expect(chosenNode("r1", "a", { r2: "a" })).toBe("a");
    expect(chosenNode("r1", "a", {})).toBe("a");
    expect(chosenNode("r1", null, { r1: "a" })).toBeNull();
  });
});

describe("the landed marker (CORE-489)", () => {
  it("is forgotten once the Sélection leaves the node, whoever moves it: going back to it is a choice", () => {
    onRunTab("r1", "a");
    useLandedNode.getState().land("r1", "a");
    useEditStore.getState().setSelection({ kind: "node", id: "b" });
    useEditStore.getState().setSelection({ kind: "node", id: "a" });
    expect(useLandedNode.getState().landed).toEqual({});
  });

  it("stays while the Sélection stays on the node", () => {
    onRunTab("r1", "a");
    useLandedNode.getState().land("r1", "a");
    useEditStore.getState().setSelection({ kind: "node", id: "a" });
    expect(useLandedNode.getState().landed).toEqual({ r1: "a" });
  });

  it("survives a switch to another Run's tab and back", () => {
    onRunTab("r1", "a");
    useLandedNode.getState().land("r1", "a");
    useEditStore.setState({ activeTabId: "__run__r2", selection: { kind: "node", id: "x" } });
    useEditStore.setState({ activeTabId: "__run__r1", selection: { kind: "node", id: "a" } });
    expect(useLandedNode.getState().landed).toEqual({ r1: "a" });
  });
});
