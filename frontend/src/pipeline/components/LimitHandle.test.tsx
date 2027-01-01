import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { ReactFlow, ReactFlowProvider, type Node } from "@xyflow/react";
import { LoopRegionNode } from "./LoopRegionNode";
import { buildLoopRegionNodes } from "./loopRegionDerivation";
import { loopPipeline } from "../model/loopDecision.fixture";
import { outOfLapsTarget } from "../model/outOfLaps";
import type { EditorPipelineDef } from "../model/pipeline";
import type { OpenPipeline } from "../store/editState";
import { useEditStore } from "../store/editStore";
import { resetToasts, useToasts } from "../../shared/ui/toast";

// jsdom lays nothing out: xyflow gets its observer, its matrix and the size of the cards here.
(globalThis as Record<string, unknown>).ResizeObserver = class {
  cb: ResizeObserverCallback;
  constructor(cb: ResizeObserverCallback) {
    this.cb = cb;
  }
  observe(target: Element) {
    this.cb([{ target } as ResizeObserverEntry], this as unknown as ResizeObserver);
  }
  unobserve() {}
  disconnect() {}
};
(globalThis as Record<string, unknown>).DOMMatrixReadOnly = class {
  m22 = 1;
};
for (const [prop, value] of [["offsetWidth", 200], ["offsetHeight", 80]] as const) {
  Object.defineProperty(HTMLElement.prototype, prop, { configurable: true, value });
}

const LOOP = "review-loop";
/** Where each 200 x 80 card is; the canvas is at zoom 1, unpanned. */
const AT: Record<string, { x: number; y: number }> = {
  coder: { x: 0, y: 0 },
  tester: { x: 0, y: 200 },
  ship: { x: 600, y: 0 },
  ask: { x: 600, y: 300 },
  docs: { x: 0, y: -300 },
  end: { x: 900, y: 0 },
};
const inside = (id: string, dx = 20, dy = 40) => ({ clientX: AT[id].x + dx, clientY: AT[id].y + dy });

const nodeTypes = { card: () => <div />, loopRegion: LoopRegionNode };

function Canvas() {
  const pipeline = useEditStore((s) => s.openTabs[0].pipeline);
  const cards: Node[] = pipeline.nodes.map((n) => ({ id: n.id, type: "card", position: AT[n.id], data: {} }));
  return (
    <ReactFlowProvider>
      <ReactFlow nodes={[...buildLoopRegionNodes(pipeline, null), ...cards]} edges={[]} nodeTypes={nodeTypes} />
    </ReactFlowProvider>
  );
}

function draw(pipeline: EditorPipelineDef = loopPipeline(), more: Partial<OpenPipeline> = {}) {
  for (const node of pipeline.nodes) node.view = AT[node.id];
  useEditStore.setState({
    openTabs: [
      { id: "p", scope: "repo", pipeline, prompts: {}, diagnostics: [], dirty: false, externalDirty: false, ...more },
    ],
    activeTabId: "p",
    history: {},
    selection: { kind: "none", id: null },
  });
  render(<Canvas />);
}
const pipeline = () => useEditStore.getState().openTabs[0].pipeline;
const target = () => outOfLapsTarget(pipeline(), LOOP);
const handle = () => screen.getByTestId("limit-handle");
const toasts = () => useToasts.getState().toasts.map((t) => t.message);

/** jsdom has no PointerEvent: a mouse event of that name carries the position. */
const pointer = (type: string, init: MouseEventInit = {}) => new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, ...init });
const press = () => act(() => void handle().dispatchEvent(pointer("pointerdown", { clientX: 220, clientY: 260 })));
const move = (to: MouseEventInit) => act(() => void window.dispatchEvent(pointer("pointermove", to)));
const release = (at: MouseEventInit) => act(() => void window.dispatchEvent(pointer("pointerup", at)));
const pullTo = (to: MouseEventInit) => {
  press();
  move(to);
  release(to);
};

beforeEach(() => resetToasts());
// A pull swallows the click that ends it, until the next task.
afterEach(() => new Promise((resolve) => setTimeout(resolve, 0)));

describe("the handle on the frame of a loop", () => {
  it("is empty without an edge and full with one", () => {
    draw();
    expect(handle()).not.toHaveAttribute("data-full");
    act(() => useEditStore.getState().setOutOfLaps(LOOP, "ask"));
    expect(handle()).toHaveAttribute("data-full");
  });

  it("pulled to a node, writes the edge where it was dropped, in one undo step", () => {
    draw();
    pullTo(inside("ask"));
    expect(target()).toBe("ask");
    expect(pipeline().edges.at(-1)?.target_anchor).toEqual({ side: "left", offset: 40 });
    pullTo(inside("ship", 100, 78));
    expect(pipeline().edges.filter((e) => e.limit)).toHaveLength(1);
    expect(pipeline().edges.at(-1)).toMatchObject({ target: { node: "ship" }, target_side: "bottom" });
    act(() => useEditStore.getState().undo());
    expect(target()).toBe("ask");
    act(() => useEditStore.getState().undo());
    expect(target()).toBeNull();
  });

  it("pulled to End, goes to End", () => {
    draw();
    pullTo(inside("end"));
    expect(target()).toBe("end");
  });

  it("draws a dashed line that turns red over a member, and refuses it with why", () => {
    draw();
    press();
    move({ clientX: 400, clientY: 200 });
    expect(screen.getByTestId("limit-pull")).not.toHaveAttribute("data-refused");
    move(inside("tester"));
    expect(screen.getByTestId("limit-pull")).toHaveAttribute("data-refused");
    release(inside("tester"));
    expect(target()).toBeNull();
    expect(toasts()).toEqual(["Pick a node outside the loop"]);
    expect(screen.queryByTestId("limit-pull")).toBeNull();
  });

  it("dropped on the empty canvas or left with Escape, changes nothing", () => {
    draw();
    pullTo({ clientX: 400, clientY: 600 });
    press();
    move(inside("ask"));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("limit-pull")).toBeNull();
    release(inside("ask"));
    expect(target()).toBeNull();
    expect(toasts()).toEqual([]);
  });

  it("clicked, opens the panel of the loop", () => {
    draw();
    press();
    release({ clientX: 220, clientY: 260 });
    fireEvent.click(handle());
    expect(useEditStore.getState().selection).toMatchObject({ kind: "region", regionId: LOOP });
  });

  it("is on a bounded loop with a frame only, and not on a Run that is followed", () => {
    const one = loopPipeline();
    one.loops![0].members = ["tester"];
    const collection = loopPipeline();
    collection.loops = [{ id: LOOP, kind: "collection", members: ["coder", "tester"], over: "items" }];
    for (const [shown, more] of [[one, {}], [collection, {}], [loopPipeline(), { scope: "run", runId: "r1" }]] as const) {
      draw(shown, more);
      expect(screen.queryByTestId("limit-handle")).toBeNull();
    }
  });
});
