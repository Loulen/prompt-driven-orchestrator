import { beforeEach, describe, expect, it } from "vitest";
import { loopPipeline } from "../model/loopDecision.fixture";
import { outOfLapsTarget } from "../model/outOfLaps";
import type { EditorPipelineDef } from "../model/pipeline";
import type { OpenPipeline, Selection } from "./editState";
import { useEditStore } from "./editStore";

const LOOP = "review-loop";
const REGION: Selection = { kind: "region", id: null, regionId: LOOP };

function open(pipeline: EditorPipelineDef, more: Partial<OpenPipeline> = {}) {
  const tab: OpenPipeline = {
    id: "p", scope: "repo", pipeline, prompts: {}, diagnostics: [], dirty: false, externalDirty: false, ...more,
  };
  useEditStore.setState({ openTabs: [tab], activeTabId: "p", history: {}, selection: REGION });
}
const store = () => useEditStore.getState();
const pipeline = () => store().openTabs[0].pipeline;
const target = () => outOfLapsTarget(pipeline(), LOOP);
const steps = () => store().history.p?.past.length ?? 0;

beforeEach(() => open(loopPipeline()));

describe("setOutOfLaps", () => {
  it("each change is one step of Undo and Redo, the loop's panel left open", () => {
    store().setOutOfLaps(LOOP, "ask");
    store().setOutOfLaps(LOOP, "ship", { target_side: "top", target_anchor: { side: "top", offset: 40 } });
    store().setOutOfLaps(LOOP, null);
    expect([target(), steps()]).toEqual([null, 3]);

    store().undo();
    expect(target()).toBe("ship");
    store().undo();
    expect(target()).toBe("ask");
    expect(store().selection).toEqual(REGION);
    store().redo();
    expect(target()).toBe("ship");
    expect(store().selection).toEqual(REGION);
    store().undo();
    store().undo();
    expect(target()).toBeNull();
  });

  it("lands where it was dropped, a second drop on the same node included", () => {
    store().setOutOfLaps(LOOP, "ask");
    store().setOutOfLaps(LOOP, "ask", { target_side: "top", target_anchor: { side: "top", offset: 40 } });
    expect(pipeline().edges.at(-1)).toMatchObject({ limit: true, target_side: "top", target_anchor: { side: "top", offset: 40 } });
    store().setOutOfLaps(LOOP, "ask", { target_anchor: { side: "left", offset: 12 } });
    expect(pipeline().edges.at(-1)).not.toHaveProperty("target_side");
  });

  it("records nothing when nothing changes or the target is refused", () => {
    store().setOutOfLaps(LOOP, null);
    store().setOutOfLaps(LOOP, "coder");
    expect(steps()).toBe(0);
    expect(store().openTabs[0].dirty).toBe(false);
  });

  it("drops the selection of an edge when one goes, its index may name another", () => {
    store().setOutOfLaps(LOOP, "ask");
    const edgeIndex = pipeline().edges.length - 1;
    store().setSelection({ kind: "edge", id: null, edgeIndex });
    store().setOutOfLaps(LOOP, "ship");
    expect(store().selection).toMatchObject({ kind: "edge", edgeIndex });
    store().setOutOfLaps(LOOP, null);
    expect(store().selection.kind).toBe("none");
  });

  it("does nothing on a Run followed, not edited for itself", () => {
    open(loopPipeline(), { scope: "run", runId: "r1" });
    store().setOutOfLaps(LOOP, "ask");
    expect(target()).toBeNull();
  });

  it("the edge deleted like any other leaves the loop waiting for the person", () => {
    store().setOutOfLaps(LOOP, "ask");
    store().deleteEdge(pipeline().edges.length - 1);
    expect(target()).toBeNull();
    expect(pipeline().loops).toHaveLength(1);
  });
});
