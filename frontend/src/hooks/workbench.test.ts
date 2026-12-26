import { act, cleanup, fireEvent, renderHook } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { useWiringStore } from "../stores/wiringStore";
import type { RunState } from "../shared/generated/RunState";
import { table } from "../test/table";
import { useBeforeUnloadGuard } from "./useBeforeUnloadGuard";
import { useDismissedNudges } from "./useDismissedNudges";
import { useInspectorTab } from "./useInspectorTab";
import { resetPageMode, usePageMode } from "./usePageMode";
import { resetPanelCollapse, useNarrowScreen, usePanelCollapse, usePanelHotkeys } from "./usePanelCollapse";
import { type Layout, useResizableLayout } from "./useResizableLayout";
import { type RightPaneRouterArgs, useRightPaneRouter } from "./useRightPaneRouter";
import { useWiringGridStep } from "./useWiringGrid";

const windowWidth = window.innerWidth;
const wide = (width: number) => act(() => void ((window.innerWidth = width), fireEvent(window, new Event("resize"))));
beforeEach(() => localStorage.clear());
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  resetPageMode();
  resetPanelCollapse();
  window.innerWidth = windowWidth;
  localStorage.clear();
});
/** Another tab of this browser writes. */
const elsewhere = (key: string | null, value?: string) => {
  if (key && value !== undefined) localStorage.setItem(key, value);
  act(() => void window.dispatchEvent(new StorageEvent("storage", { key })));
};

const NOTHING = { kind: "none", id: null } as const;
const node = (id: string) => ({ kind: "node", id }) as const;

/** The workbench around the right pane: what is selected, open and shown, and what the pane then is. */
function rightPane(start: Partial<RightPaneRouterArgs> = {}) {
  const held = renderHook(
    (over: Partial<RightPaneRouterArgs>) => {
      const [selectedTriggerId, setSelectedTriggerId] = useState<string | null>(null);
      const [infoPanelOpen, setInfoPanelOpen] = useState(false);
      const pane = useRightPaneRouter({
        selection: NOTHING, editActiveTabId: null, hasEditTab: false, triggerOpenedTabId: null, selectedRun: null,
        triggers: [{ id: "t1", pipeline_id: "p1" }, { id: "t2", pipeline_id: "p2" }, { id: "t3", pipeline_id: "gone" }] as never,
        pipelines: [{ id: "p1" }, { id: "p2", prompt_required: false }] as never,
        ...{ selectedTriggerId, setSelectedTriggerId, infoPanelOpen, setInfoPanelOpen }, ...over,
      });
      return { ...pane, setSelectedTriggerId, setInfoPanelOpen };
    },
    { initialProps: start },
  );
  let props = start;
  return {
    show: (over: Partial<RightPaneRouterArgs>) => held.rerender((props = { ...props, ...over })),
    trigger: (id: string | null) => act(() => held.result.current.setSelectedTriggerId(id)),
    info: (open: boolean) => act(() => held.result.current.setInfoPanelOpen(open)),
    seen: () => {
      const { paneOwner, selectedTrigger, collapsed, triggerPromptRequired } = held.result.current;
      return `${paneOwner}${selectedTrigger ? ` ${selectedTrigger.id}${triggerPromptRequired ? ", asks for a prompt" : ""}` : ""}${collapsed ? ", folded" : ""}`;
    },
    node: () => held.result.current.runNode,
  };
}

it("the right pane follows what the reader opens, and lets go of a Trigger as soon as they turn to the canvas", () => {
  const pane = rightPane();
  const steps: [string, () => void, string][] = [
    ["the home screen", () => {}, "selectedNode, folded"],
    ["a pipeline is open", () => pane.show({ hasEditTab: true, editActiveTabId: "p1" }), "editTab, folded"],
    ["Pipeline info", () => pane.info(true), "info"],
    ["another pipeline", () => pane.show({ editActiveTabId: "p2" }), "editTab, folded"],
    ["Pipeline info again, then the pipeline is renamed", () => (pane.info(true), pane.show({ editActiveTabId: "p2bis", tabRekey: { from: "p2", to: "p2bis" } })), "info"],
    ["Pipeline info is closed", () => pane.info(false), "editTab, folded"],
    ["a node", () => pane.show({ selection: node("n1") }), "editTab"],
    ["a Trigger, which opens its pipeline", () => (pane.trigger("t1"), pane.show({ triggerOpenedTabId: "p1", editActiveTabId: "p1", selection: NOTHING })), "trigger t1, asks for a prompt"],
    ["its Pipeline info", () => pane.info(true), "info t1, asks for a prompt"],
    ["closed", () => pane.info(false), "trigger t1, asks for a prompt"],
    ["a node of that pipeline", () => pane.show({ selection: node("n1") }), "editTab"],
    ["a Trigger that asks for no prompt", () => pane.trigger("t2"), "trigger t2"],
    ["another tab", () => pane.show({ editActiveTabId: "p2" }), "editTab"],
    ["a Trigger whose pipeline is gone", () => pane.trigger("t3"), "trigger t3"],
    ["a Trigger deleted since", () => pane.trigger("deleted"), "editTab"],
    ["a page, its guide folded", () => pane.show({ pageOpen: true }), "page, folded"],
    ["its guide", () => pane.show({ guideShown: true }), "page"],
    ["the page of the node shown, without a guide", () => pane.show({ guideShown: false, pageKeepsNode: true }), "editTab"],
  ];
  const got = steps.map(([what, gesture]) => (gesture(), [what, pane.seen()]));
  expect(got).toEqual(steps.map(([what, , shows]) => [what, shows]));
});

it("on a Run, the pane shows its panel, its node even before it starts, and an archived Run's notice", () => {
  const run = (status: string, more: Partial<RunState> = {}) =>
    ({ run_id: "r1", status, nodes: { n1: { node_id: "n1", status: "running" } }, node_defs: [{ id: "n1", node_type: "agent" }, { id: "n2", node_type: "agent" }, { id: "n3", node_type: "agent", on_demand: true }, { id: "s", node_type: "start" }, { id: "e", node_type: "end" }], ...more }) as unknown as RunState;
  const waiting = { status: "pending", iter: 0, started_at: null, completed_at: null, failure_reason: null, frontmatter_retries: 0, iterations: [] };
  const shown = (status: string, id: string) => rightPane({ selection: node(id), selectedRun: run(status) }).node();
  expect(shown("running", "n2")).toEqual({ node_id: "n2", ...waiting });
  const ids = ["n1", "n2", "n3", "s", "e", "gone"];
  const of = (status: string) => ids.map((id) => shown(status, id)?.status ?? null);
  expect({ running: of("running"), completed: of("completed"), archived: of("archived") }).toEqual({ running: ["running", "pending", "pending", null, null, null], completed: ["running", null, "pending", null, null, null], archived: ["running", null, null, null, null, null] });
  expect([rightPane({ selection: node("n1") }).node(), rightPane({ selectedRun: run("running") }).node(), rightPane({ selection: { kind: "node", id: null }, selectedRun: run("running") }).node()]).toEqual([null, null, null]);

  const tab = (over: Partial<RightPaneRouterArgs>) => rightPane(over).seen();
  const [start_node, end_node] = [{ id: "s" }, { id: "e" }] as never[];
  table(
    {
      "a Run's tab, nothing selected": [{ hasEditTab: true, editActiveTabId: "r1", isRunTab: true, selectedRun: run("running") }, "editTab"],
      "a Run's tab not loaded yet": [{ hasEditTab: true, editActiveTabId: "r1", isRunTab: true }, "editTab, folded"],
      "without a tab, nothing selected": [{ selectedRun: run("running") }, "selectedNode, folded"],
      "without a tab, a node": [{ selectedRun: run("running"), selectedNodeId: "n1" }, "selectedNode"],
      "without a tab, a node that has not started": [{ selectedRun: run("running"), selectedNodeId: "n2" }, "selectedNode, folded"],
      "without a tab, an archived Run": [{ selectedRun: run("archived") }, "selectedNode"],
      "Start": [{ selectedRun: run("running", { start_node }), selectedNodeId: "s" }, "selectedNode"],
      "Start of an archived Run that says nothing of it": [{ selectedRun: run("archived"), selectedNodeId: "s" }, "selectedNode, folded"],
      "End": [{ selectedRun: run("running", { end_node }), selectedNodeId: "e" }, "selectedNode"],
      "End that says nothing yet": [{ selectedRun: run("running"), selectedNodeId: "e" }, "selectedNode, folded"],
      "End of an archived Run": [{ selectedRun: run("archived"), selectedNodeId: "e" }, "selectedNode"],
    } as Record<string, [Partial<RightPaneRouterArgs>, string]>,
    tab,
  );
});

const sizes = (text: string): Layout => Object.fromEntries(text.split(" ").map((size, i) => [["left", "center", "right"][i], Number(size)]));
const shares = (layout: Layout) => [layout.left, layout.center, layout.right].join(" ");

it("the panes keep the widths they were given, each mode its own, and a folded one opens again at its pixels", () => {
  const PANES = ["left", "center", "right"];
  const DEFAULTS = sizes("15 60 25");
  const stored = (mode = "run") => localStorage.getItem(`pdo.layout.${mode}`);
  const open = (options: Parameters<typeof useResizableLayout>[3] = {}, mode: "run" | "edit" = "run") => {
    const { result } = renderHook(() => useResizableLayout(mode, PANES, DEFAULTS, options));
    return {
      opens: shares(result.current.defaultLayout),
      minSizePx: result.current.minSizePx,
      drag: (to: string) => (act(() => result.current.onLayoutChanged(sizes(to))), shares(JSON.parse(stored(mode)!))),
      width: (pane: string) => result.current.persistedSize(pane),
      /** The width of the panes together, the kept shares being parts of it. */
      of: () => result.current.persistedWidth(),
    };
  };
  expect([open().opens, open().minSizePx]).toEqual(["15 60 25", 100]);
  // What the browser kept, and what it cannot use.
  table(
    {
      "as left": ['{"left":25,"center":50,"right":25}', "25 50 25"],
      "one too narrow: the others give": ['{"left":2,"center":94,"right":4}', "5 90 5"],
      "a sum a little off": ['{"left":20,"center":60.005,"right":20}', "20 60.005 20"],
      "all of them too narrow": ['{"left":1,"center":1,"right":1}', "33.33 33.33 33.33"],
      "a sum over a hundred": ['{"left":50,"center":100,"right":50}', "25 50 25"],
      "not JSON": ["not-json", "15 60 25"], "a list": ["[25,50,25]", "15 60 25"], "nothing": ["null", "15 60 25"],
      "a pane missing": ['{"left":50,"center":50}', "15 60 25"], "a width that is no number": ['{"left":"20","center":60,"right":20}', "15 60 25"], "a negative one": ['{"left":-5,"center":80,"right":25}', "15 60 25"],
    },
    (kept) => (localStorage.setItem("pdo.layout.run", kept), open().opens),
  );
  localStorage.clear();
  const [run, edit] = [open(), open({}, "edit")];
  expect([run.drag("22 53 25"), stored("edit"), edit.drag("30 40 30"), stored()]).toEqual(["22 53 25", null, "30 40 30", '{"left":22,"center":53,"right":25}']);
  expect([open().opens, open({}, "edit").opens]).toEqual(["22 53 25", "30 40 30"]);
  // A width kept is fitted to the window it opens in, the default ones are not.
  const restore = (kept: Layout) => ({ ...kept, left: kept.left * 2, center: kept.center - kept.left });
  expect(open({ restore }).opens).toBe("44 31 25");
  localStorage.clear();
  expect(open({ restore }).opens).toBe("15 60 25");

  // A pane folded to nothing keeps its last width, taken from the canvas.
  const [LEFT, RIGHT] = ["left", "right"].map((panelId) => ({ panelId, absorbInto: "center" }));
  const one = open({ collapsible: RIGHT });
  expect([one.drag("15 50 35"), one.drag("15 85 0"), one.width("right"), one.drag("20 79.6 0.4"), one.drag("20 79.4 0.6"), one.width("nowhere")]).toEqual(["15 50 35", "15 50 35", 35, "20 44.6 35", "20 79.4 0.6", undefined]);
  localStorage.clear();
  const both = open({ collapsible: [LEFT, RIGHT] });
  expect([both.drag("20 50 30"), both.drag("0 70 30"), both.drag("0 100 0"), both.width("left"), both.width("right")]).toEqual(["20 50 30", "20 50 30", "20 50 30", 20, 30]);
  // Where the panes got more room meanwhile, it is its pixels that count: 400 px of 1000, then of 1250.
  localStorage.setItem("pdo.layout.run", '{"left":20,"center":40,"right":40}');
  let width = 1000;
  const grown = open({ collapsible: RIGHT, groupWidth: () => width });
  width = 1250;
  // The canvas has no room to give the pane back: what is kept stays, in shares of the width it was taken in.
  expect([grown.width("right"), grown.drag("97 3 0"), grown.width("right"), grown.of()]).toEqual([32, "20 40 40", 32, 1000]);
  expect([grown.drag("16 84 0"), grown.width("right"), grown.of()]).toEqual(["16 52 32", 32, 1250]);
  localStorage.setItem("pdo.layout.run", '{"left":20,"center":40,"right":40}');
  width = 0;
  const unknown = open({ collapsible: RIGHT, groupWidth: () => width });
  width = 1000;
  expect([unknown.width("right"), unknown.drag("20 80 0")]).toEqual([40, "20 40 40"]);
});

it("folding a side panel is remembered by the browser, or by the page alone when the browser stores nothing", () => {
  const runs = renderHook(() => usePanelCollapse("runs")).result;
  const again = renderHook(() => usePanelCollapse("runs")).result;
  const path = renderHook(() => usePanelCollapse("path")).result;
  const seen = () => [runs.current.collapsed, again.current.collapsed, path.current.collapsed];
  const states = [seen()];
  const after = (gesture: () => void) => (act(gesture), states.push(seen()));
  after(() => runs.current.toggle());
  after(() => path.current.setCollapsed(true));
  after(() => again.current.toggle());
  localStorage.setItem("pdo.ui.collapsed.runs", "1");
  after(() => void window.dispatchEvent(new StorageEvent("storage", { key: "another.key" })));
  after(() => void window.dispatchEvent(new StorageEvent("storage", { key: "pdo.ui.collapsed.runs" })));
  localStorage.clear();
  after(() => void window.dispatchEvent(new StorageEvent("storage", { key: null })));
  expect(states).toEqual([[false, false, false], [true, true, false], [true, true, true], [false, false, true], [false, false, true], [true, true, true], [false, false, false]]);

  for (const refuse of ["getItem", "setItem"] as const) vi.spyOn(Storage.prototype, refuse).mockImplementation(() => { throw new Error("private mode"); });
  after(() => runs.current.toggle());
  after(() => runs.current.toggle());
  expect(states.slice(-2)).toEqual([[true, true, true], [false, false, true]]);
});

it("`[` and `]` fold the panels while the hotkeys are on, and take the key", () => {
  const folded: string[] = [];
  const { rerender, unmount } = renderHook(({ on, name }) => usePanelHotkeys(() => folded.push(`left ${name}`), () => folded.push(`right ${name}`), on), { initialProps: { on: true as boolean | undefined, name: "a" } });
  const press = (key: string) => fireEvent.keyDown(document.body, { key });
  const left = [press("["), press("x")];
  rerender({ on: true, name: "b" });
  left.push(press("]"));
  rerender({ on: false, name: "b" });
  left.push(press("["));
  rerender({ on: undefined, name: "c" });
  left.push(press("["));
  unmount();
  left.push(press("["));
  expect([folded, left]).toEqual([["left a", "right b", "left c"], [false, true, false, true, false, true]]);
});

it("a narrow screen opens on the Chat, unless a mode was chosen, here or in another tab", () => {
  const { result } = renderHook(() => ({ ...usePageMode(), narrow: useNarrowScreen() }));
  const other = renderHook(() => usePageMode()).result; // alone: nothing else makes it look again
  const seen: unknown[] = [];
  const look = () => seen.push([result.current.mode, result.current.narrow]);
  for (const width of [1400, 769, 768, 390]) {
    wide(width);
    look();
    expect(other.current.mode).toBe(result.current.mode);
  }
  act(() => result.current.setMode("canvas"));
  look();
  expect(localStorage.getItem("pdo.ui.pageMode")).toBe("canvas");
  wide(1400);
  look();
  elsewhere("pdo.ui.pageMode", "chat");
  look();
  elsewhere("another.key", "x");
  localStorage.clear();
  elsewhere("another.key");
  look();
  elsewhere(null);
  look();
  expect(seen).toEqual([["canvas", false], ["canvas", false], ["chat", true], ["chat", true], ["canvas", true], ["canvas", false], ["chat", false], ["chat", false], ["canvas", false]]);
  expect(other.current.mode).toBe(result.current.mode);
  // A browser that stores nothing keeps the choice for the page.
  for (const refuse of ["getItem", "setItem"] as const) vi.spyOn(Storage.prototype, refuse).mockImplementation(() => { throw new Error("private mode"); });
  act(() => result.current.setMode("chat"));
  look();
  act(() => resetPageMode());
  look();
  expect(seen.slice(-2)).toEqual([["chat", false], ["canvas", false]]);
});

it("the inspector opens on the Run of a Run, on the configuration of a pipeline, and stays on the tab chosen for it", () => {
  const { result, rerender } = renderHook(({ key, run }) => useInspectorTab(key, run), { initialProps: { key: "a" as string | null, run: true } });
  const seen = [result.current.activeTab];
  const then = (key: string | null, run: boolean) => (rerender({ key, run }), seen.push(result.current.activeTab));
  act(() => result.current.setActiveTab("edit"));
  then("a", true);
  then("b", true);
  then("b", false);
  act(() => result.current.setActiveTab("run"));
  then("b", false);
  act(() => result.current.setActiveTab(null));
  then("b", false);
  expect(seen).toEqual(["run", "edit", "run", "edit", "run", "edit"]);
});

it("a nudge dismissed stays so for its pipeline, and only for it", () => {
  const { result, rerender } = renderHook(({ tab }) => useDismissedNudges(tab), { initialProps: { tab: "a" } });
  const seen = [[...result.current.dismissed]];
  const look = () => seen.push([...result.current.dismissed]);
  act(() => result.current.dismiss("one"));
  const before = result.current.dismissed;
  act(() => result.current.dismiss("one"));
  expect(result.current.dismissed).toBe(before);
  act(() => result.current.dismiss("two"));
  look();
  rerender({ tab: "b" });
  look();
  act(() => result.current.dismiss("three"));
  look();
  rerender({ tab: "a" });
  look();
  expect(seen).toEqual([[], ["one", "two"], [], ["three"], ["one", "two"]]);
  expect([...renderHook(() => useDismissedNudges("b")).result.current.dismissed]).toEqual(["three"]);
});

it("leaving the page is asked about only while there is something to lose", () => {
  const leave = () => {
    const event = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const { rerender, unmount } = renderHook(({ dirty }) => useBeforeUnloadGuard(dirty), { initialProps: { dirty: false } });
  const seen = [leave()];
  rerender({ dirty: true });
  seen.push(leave());
  rerender({ dirty: false });
  seen.push(leave());
  rerender({ dirty: true });
  unmount();
  seen.push(leave());
  expect(seen).toEqual([false, true, false, false]);
});

it("the wiring grid is the one of the pipeline on screen, else the reader's", () => {
  const reader = useWiringStore.getState().defaultGridSize;
  const { result } = renderHook(() => useWiringGridStep());
  const seen: number[] = [];
  const set = (change: () => void) => (act(change), seen.push(result.current));
  set(() => useWiringStore.setState({ defaultGridSize: "L" }));
  set(() => useEditStore.setState({ openTabs: [{ id: "a", pipeline: { grid_size: "S" } }, { id: "b", pipeline: {} }] as never, activeTabId: "a" }));
  set(() => useEditStore.setState({ activeTabId: "b" }));
  act(() => (useEditStore.setState({ openTabs: [], activeTabId: null }), useWiringStore.setState({ defaultGridSize: reader })));
  expect(seen).toEqual([40, 20, 40]);
});
