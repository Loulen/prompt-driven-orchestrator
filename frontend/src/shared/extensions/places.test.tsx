/**
 * What extensions add on the app's own screens (ADR-0081): entries in the menus and the bars of a row, a card, a tab
 * or a file, marks on a row and on the Start and End cards of a Run, tabs and sections of a detail, filters of a list.
 */
import { ReactFlowProvider, type Node } from "@xyflow/react";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState, type ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import { resetAppearance, updateAppearance } from "../../hooks/useAppearance";
import { CanvasContextMenuHost, type CanvasMenu } from "../../pipeline/components/CanvasContextMenu";
import { EditNode } from "../../pipeline/components/EditNode";
import EndInspector from "../../pipeline/components/EndInspector";
import LibraryRow from "../../pipeline/components/LibraryRow";
import PipelineInfoPanel from "../../pipeline/components/PipelineInfoPanel";
import RunToolbarActions from "../../pipeline/components/RunToolbarActions";
import StartInspector from "../../pipeline/components/StartInspector";
import TabBar from "../../pipeline/components/TabBar";
import type { EditorPipelineDef } from "../../pipeline/model/pipeline";
import { useEditStore } from "../../pipeline/store/editStore";
import { useCanvasCompaction } from "../../pipeline/store/useCanvasCompaction";
import type { OpenPipeline } from "../../pipeline/store/editState";
import ReviewFileHeader from "../../review/components/ReviewFileHeader";
import NodeDetailHeader from "../../run/components/nodeDetail/NodeDetailHeader";
import TriggerDetailPanel from "../../trigger/components/TriggerDetailPanel";
import TriggerRow from "../../trigger/components/triggersList/TriggerRow";
import TriggersListPanel from "../../trigger/components/TriggersListPanel";
import type { DiffFile } from "../generated/DiffFile";
import type { NodeState } from "../generated/NodeState";
import type { RunListEntry } from "../generated/RunListEntry";
import type { RunState } from "../generated/RunState";
import type { TriggerListEntry } from "../generated/TriggerListEntry";
import type { UiContribution } from "../generated/UiContribution";
import type { CommandContext, DecorationContext, DecorationProps, ListFilterProps, MarkerContext, SectionProps, TabProps } from "./contract";
import ExtensionContextProvider from "./ExtensionContextProvider";
import ExtensionDecorations from "./ExtensionDecorations";
import { resetExtensions } from "./store";

let daemon: ReturnType<typeof fakeDaemon>;
let called: CommandContext[];
beforeEach(() => {
  daemon = fakeDaemon();
  called = [];
  resetAppearance();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  resetExtensions();
  localStorage.clear();
  useEditStore.setState(useEditStore.getInitialState(), true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const PROJECT = { id: "p1", name: "Shop", members: ["/r/shop"], attributes: { "test/by": "alice" } };
const OTHER = { id: "p2", name: "Api", members: ["/r/api"], attributes: {} };
const CODER: NodeState = { node_id: "coder", status: "completed", iter: 1, started_at: null, completed_at: null, failure_reason: null, iterations: [], frontmatter_retries: 0 };
const RUN: RunState = {
  run_id: "r1", pipeline_name: "ship", name: "Add a cart", status: "running", input: null, started_at: null, completed_at: null, nodes: { coder: CODER }, edges: [], node_defs: [], sandbox: "off",
  loop_states: {}, foreach_states: {}, collection_states: {}, switch_states: {}, sessions_spawned: 1, project_id: "p1", attributes: { "test/by": "bob" },
};
const LISTED: RunListEntry = { run_id: "r1", pipeline_name: "ship", status: "running", stalled: false, started_at: null, effective_repo: "/r/shop", project_id: "p1" };
const trigger = (id: string, over: Partial<TriggerListEntry> = {}): TriggerListEntry => ({
  id, name: id, pipeline_id: "ship", pipeline_name: "ship", effective_repo: "/r/shop", project_id: "p1", input_template: "", variables: {}, cron: "0 9 * * *", overlap_policy: "skip", auto_name: true, enabled: false, ...over,
});
const FILE: DiffFile = { old_path: null, new_path: "src/lib.rs", status: "modified", additions: 1, deletions: 0, binary: false, hunks: [] };
const SHIP: EditorPipelineDef = {
  name: "ship", version: "1.0", variables: {}, loops: [],
  nodes: [
    { id: "start", name: "Start", type: "start", inputs: [], outputs: [{ name: "prompt" }], interactive: false, view: { x: 0, y: 0 } },
    { id: "coder", name: "Coder", type: "agent", inputs: [], outputs: [{ name: "plan" }], interactive: false, view: { x: 0, y: 100 } },
    { id: "end", name: "Done", type: "end", inputs: [], outputs: [], interactive: false, view: { x: 0, y: 200 } },
  ],
  edges: [{ source: { node: "start", port: "prompt" }, target: { node: "coder", port: "task" } }],
} as unknown as EditorPipelineDef;
const tab = (id: string, over: Partial<OpenPipeline> = {}): OpenPipeline => ({ id, scope: "repo", pipeline: { ...SHIP, name: `Pipeline ${id}` }, prompts: {}, diagnostics: [], dirty: false, externalDirty: false, ...over });

/** What every place hands besides: the Run on screen and its Projet. */
const HERE = {
  run: { id: "r1", name: "Add a cart", pipeline: "ship", status: "running", attributes: { "test/by": "bob" } },
  project: { id: "p1", name: "Shop", attributes: { "test/by": "alice" } },
};
const own = vi.fn();
const nothing = () => {};
const App = ({ children }: { children: ReactNode }) => (
  <ExtensionContextProvider selectedRun={RUN} runs={[LISTED]} projects={[PROJECT, OTHER]}>{children}</ExtensionContextProvider>
);
function Canvas({ on, run = null }: { on: Omit<CanvasMenu, "x" | "y">; run?: RunState | null }) {
  const [menu, setMenu] = useState<CanvasMenu | null>({ ...on, x: 1, y: 1 });
  return <CanvasContextMenuHost contextMenu={menu} setContextMenu={setMenu} pipeline={SHIP} run={run} onExportNode={own} />;
}
const click = (id: string) => () => fireEvent.click(screen.getByTestId(id));
/** Where an extension adds an entry: the screen, how its menu opens, what holds the entries. */
const PLACES: [string, ReactNode, (() => void) | null, string][] = [
  ["trigger/item/menu", <TriggerRow trigger={trigger("t1", { attributes: { "test/by": "alice" } })} isSelected={false} rowSelected={false} onSelect={own} onSelectControl={own} onDelete={own} onToggle={own} />, click("trigger-row-menu"), "trigger-row-menu-content"],
  ["pipeline/item/menu", <LibraryRow name="Ship" showDuplicate onOpen={own} onDuplicate={own} onDelete={own} deleteTitle="Delete pipeline" menuEntity={{ kind: "pipeline", id: "ship", name: "Ship", attributes: {} }} />, click("pipeline-row-menu"), "pipeline-row-menu-content"],
  ["canvas/node/menu", <Canvas on={{ type: "node", id: "coder" }} run={RUN} />, null, "canvas-context-menu"],
  ["canvas/edge/menu", <Canvas on={{ type: "edge", id: "e-0", edgeIndex: 0 }} />, null, "canvas-context-menu"],
  ["tab/menu", <TabBar />, () => fireEvent.contextMenu(screen.getByRole("tab", { name: "b.yaml" })), "tab-context-menu"],
  ["node/toolbar", <div data-testid="bar"><NodeDetailHeader node={CODER} nodeName="Coder" hasMultipleIters={false} selectedIter={1} onSelectIter={own} /></div>, null, "bar"],
  ["run/toolbar", <div data-testid="bar"><RunToolbarActions run={RUN} /></div>, null, "bar"],
  ["review/file", <div data-testid="bar"><ReviewFileHeader runId="r1" file={FILE} pair={{ from: "fork", to: "tip" }} collapsed={false} onToggle={own} nDrafts={0} nOutdated={0} sentStates={{ open: 0, proposed: 0, resolved: 0 }} /></div>, null, "bar"],
];

it("an action stands in its place among the screen's own, before what deletes, and its command is handed what it was pressed on", async () => {
  const screens: Record<string, unknown> = {};
  for (const [location, ui, open, holder] of PLACES) {
    const show = async (contributions: UiContribution[]) => {
      cleanup();
      resetExtensions();
      serveExtensions(daemon, [anExtension("demo", contributions)], { demo: { go: (context: CommandContext) => void called.push(context) } });
      useEditStore.setState({ openTabs: [tab("a"), tab("b")], activeTabId: "a" });
      render(<App>{ui}</App>);
      await settle();
      open?.();
      await settle();
      return seen(screen.getByTestId(holder));
    };
    const bare = await show([]);
    const added = await show([at(location, "action", "go", { label: "Do it" })]);
    own.mockClear();
    called = [];
    fireEvent.click(screen.getByTestId("extension-action-demo:go"));
    await settle();
    expect(called).toEqual([expect.objectContaining({ ...HERE, location, extension: { id: "demo", name: "Demo" }, contribution: "go" })]);
    const given = Object.fromEntries(Object.entries(called[0]).filter(([key]) => !["run", "project", "location", "extension", "contribution"].includes(key)));
    // The row is not opened, the file not folded, the tab not closed.
    expect([own.mock.calls.length, useEditStore.getState().openTabs.length]).toEqual([0, 2]);
    screens[location] = { bare, added, given };
  }
  expect(screens).toEqual({
    "trigger/item/menu": {
      bare: ["[<power> Enable]", "[<copy> Copy trigger id]", "---", "[<trash2> Delete]"],
      added: ["[<power> Enable]", "[<copy> Copy trigger id]", "---", "Demo", "[DDo it]", "---", "[<trash2> Delete]"],
      given: { entity: { kind: "trigger", id: "t1", name: "t1", pipeline: "ship", enabled: false, attributes: { "test/by": "alice" }, last_editor: null, suspension: null } },
    },
    "pipeline/item/menu": {
      bare: ["[<folder-open> Open]", "[<copy> Duplicate]", "---", "[<trash2> Delete pipeline]"],
      added: ["[<folder-open> Open]", "[<copy> Duplicate]", "---", "Demo", "[DDo it]", "---", "[<trash2> Delete pipeline]"],
      given: { entity: { kind: "pipeline", id: "ship", name: "Ship", attributes: {} } },
    },
    "canvas/node/menu": {
      bare: ["[<copy>Duplicate]", "[<file-down>Export as YAML…]", "[<trash2>Delete]"],
      added: ["[<copy>Duplicate]", "[<file-down>Export as YAML…]", "---", "Demo", "[DDo it]", "---", "[<trash2>Delete]"],
      given: { entity: { kind: "node", id: "coder", name: "Coder", type: "agent", status: "completed", attributes: {} }, pipeline: { id: "a", name: "ship", run: "r1" } },
    },
    "canvas/edge/menu": {
      bare: ["[<trash2>Delete edge]"],
      added: ["Demo", "[DDo it]", "---", "[<trash2>Delete edge]"],
      given: { entity: { kind: "edge", id: "start.prompt->coder.task", from: "start", to: "coder", attributes: {} }, pipeline: { id: "a", name: "ship", run: null } },
    },
    "tab/menu": {
      bare: ["[Close]", "[Close others]", "[off Close to the right]", "[Close all]"],
      added: ["[Close]", "[Close others]", "[off Close to the right]", "[Close all]", "---", "Demo", "[DDo it]"],
      given: { entity: { kind: "pipeline", id: "b", name: "Pipeline b", attributes: {} } },
    },
    "node/toolbar": {
      bare: ["<circle-check: Completed> Completed", "Coder", "<repeat> Iteration 1 [<copy> Copy node id]"],
      added: ["<circle-check: Completed> Completed", "Coder", "<repeat> Iteration 1 [D] [<copy> Copy node id]"],
      given: { entity: { kind: "node", id: "coder", name: "Coder", type: null, status: "completed", attributes: {} } },
    },
    "run/toolbar": { bare: [], added: ["[D]"], given: {} },
    "review/file": {
      bare: ["[<chevron-down> M src/ lib.rs] +1 −0 [<copy> Copy path] <square-arrow-out-up-right>"],
      added: ["[<chevron-down> M src/ lib.rs] +1 −0 [D] [<copy> Copy path] <square-arrow-out-up-right>"],
      given: {
        entity: { kind: "file", id: "src/lib.rs", name: "lib.rs", path: "src/lib.rs", status: "modified", attributes: {} },
        file: { run: "r1", path: "src/lib.rs", status: "modified" },
        review: { from: "fork", to: "tip" },
      },
    },
  });
});

const Badge = ({ entity, context }: DecorationProps) => <i>{`${context.location} of ${entity?.id ?? "nothing"}`}</i>;
const Boom = () => { throw new Error("boom"); };
const demo = (contributions: UiContribution[], more: object = {}) => serveExtensions(daemon, [anExtension("demo", contributions)], { demo: { Badge, Boom, Nothing: () => null, ...more } });
const mark = (location: string, id: string, component = "Badge", more: object = {}) => at(location, "decoration", id, { component, ...more });

it("a mark sits at the end of its row's first line, in order, a failing one shown by its own « ! »", async () => {
  const marks = (location: string) => [mark(location, "one"), mark(location, "broken", "Boom"), mark(location, "hidden", "Badge", { when: { has: "nothing" } }), mark(location, "two")];
  demo([...marks("trigger/item"), ...marks("statusbar"), mark("review/file", "one", "Badge", { when: { eq: ["entity.id", "src/lib.rs"] } }), at("review/file", "action", "go")], { go: () => {} });
  const { container } = render(
    <App>
      <TriggerRow trigger={trigger("t1", { name: "Nightly" })} isSelected={false} rowSelected={false} onSelect={own} onSelectControl={own} onDelete={own} onToggle={own} />
      <hr />
      <ExtensionDecorations<DecorationContext> location="statusbar" extra={{ entity: null }} />
      <hr />
      <ExtensionDecorations<DecorationContext> location="review/file" extra={{ entity: { kind: "file", id: "src/lib.rs", attributes: {} } }} />
      <hr />
      <div data-testid="none"><ExtensionDecorations<DecorationContext> location="review/file" extra={{ entity: { kind: "file", id: "README.md", attributes: {} } }} /></div>
    </App>,
  );
  await settle();
  expect(seen(container)).toEqual([
    "[ Enable trigger] Nightly trigger/item of t1 ! trigger/item of t1 <circle: Never fired> ship <calendar-clock> off [<trash2> Delete trigger] [<ellipsis> More actions for Nightly]",
    "statusbar of nothing ! statusbar of nothing review/file of src/lib.rs",
  ]);
  // On one line in a row of a list, over several where there is room.
  expect(["trigger/item", "statusbar"].map((place) => [...screen.getByTestId(`extension-decorations-${place}`).classList].filter((c) => /flex/.test(c)).join(" "))).toEqual(["inline-flex flex-nowrap", "inline-flex flex-wrap"]);
  expect(screen.getAllByTitle("This element of the extension demo failed.").map((e) => e.textContent)).toEqual(["!", "!"]);
  expect(screen.getByTestId("none")).toBeEmptyDOMElement();
});

/** The cards of a Run's canvas, or of the editor, as the canvas places them. */
function Cards({ over }: { over: Partial<OpenPipeline> }) {
  const [cards] = useState((): Node[] => SHIP.nodes.map((n) => ({ id: n.id, position: { x: 0, y: n.view!.y }, data: { nodeType: n.type, nodeId: n.id, label: n.name, status: "pending", inputs: n.inputs, outputs: n.outputs, interactive: false, reached: n.id === "end", inRun: true } })));
  const { placed } = useCanvasCompaction(tab("r", over), SHIP, cards);
  return placed.map((card) => {
    const props = { id: card.id, data: card.data, type: "edit", selected: false, zIndex: 0, isConnectable: true, positionAbsoluteX: 0, positionAbsoluteY: 0, dragging: false, deletable: true, selectable: true, draggable: true };
    return <section key={card.id} data-testid="card" title={`${card.id} at ${Math.round(card.position.y)}`}><EditNode {...(props as unknown as Parameters<typeof EditNode>[0])} /></section>;
  });
}
const cards = () =>
  screen.getAllByTestId("card").map((card) => {
    const row = within(card).queryByTestId("marker-row");
    // The stylesheet makes the card as tall as its row by this mark alone.
    expect([card.title, within(card).getByTestId("node-card").hasAttribute("data-decorated")]).toEqual([card.title, row !== null]);
    return `${card.title}: ${row ? seen(row).join(" ") || "an empty row" : "bare"}`;
  });

it("the Start and End cards of a Run make room for the extensions' marks, a work card and the editor never do", async () => {
  const told: unknown[] = [];
  const Spy = ({ context, entity }: DecorationProps) => (told.push({ entity, marker: (context as unknown as MarkerContext).marker }), null);
  const canvases: Record<string, unknown> = {};
  const show = async (name: string, contributions: UiContribution[], over: Partial<OpenPipeline> = { runId: "r1" }) => {
    cleanup();
    resetExtensions();
    demo(contributions, { Spy });
    render(<App><ReactFlowProvider><Cards over={over} /></ReactFlowProvider></App>);
    await settle();
    canvases[name] = cards();
  };
  const both = [mark("marker/item", "one"), mark("canvas/node", "old")];
  await show("no mark", [mark("canvas/node", "old")]);
  await show("the editor", both, {});
  await show("a Run edited for itself", both, { runId: "r1", runEditing: true });
  await show("End alone", [mark("marker/item", "one", "Badge", { when: { eq: ["marker.type", "end"] } })]);
  await show("a mark that shows nothing", [mark("marker/item", "spy", "Spy")]);
  await show("a mark that fails", [mark("marker/item", "broken", "Boom")]);
  await show("a mark", both);
  // Each keeps its name, on a line of its own over the marks.
  expect([...document.querySelectorAll(".cv-mk__head")].map((head) => head.textContent)).toEqual(["Start", "Done"]);
  act(() => updateAppearance((a) => ({ ...a, compactNodes: true })));
  canvases["with Compact nodes"] = cards();
  act(() => updateAppearance((a) => ({ ...a, compactNodes: false, elements: { ...a.elements, "run.canvas.ext.demo:one": false } })));
  canvases["a mark the Appearance hides"] = cards();
  expect(canvases).toEqual({
    "no mark": ["start at 0: bare", "coder at 100: bare", "end at 184: bare"],
    "the editor": ["start at 0: bare", "coder at 100: bare", "end at 200: bare"],
    "a Run edited for itself": ["start at 0: bare", "coder at 100: bare", "end at 200: bare"],
    "End alone": ["start at 0: bare", "coder at 100: bare", "end at 184: marker/item of end"],
    "a mark that shows nothing": ["start at 0: an empty row", "coder at 123: bare", "end at 207: an empty row"],
    "a mark that fails": ["start at 0: !", "coder at 123: bare", "end at 207: !"],
    "a mark": ["start at 0: marker/item of start", "coder at 123: bare", "end at 207: marker/item of end"],
    "with Compact nodes": ["start at 0: marker/item of start", "coder at 123: bare", "end at 188: marker/item of end"],
    "a mark the Appearance hides": ["start at 0: bare", "coder at 100: bare", "end at 184: bare"],
  });
  expect(told.slice(-2)).toEqual([
    { entity: { kind: "node", id: "start", type: "start", name: "Start", attributes: {} }, marker: { run: "r1", node: "start", type: "start", reached: true } },
    { entity: { kind: "node", id: "end", type: "end", name: "Done", attributes: {} }, marker: { run: "r1", node: "end", type: "end", reached: true } },
  ]);
});

it("the Start and End panels, a Trigger's and a Run's detail take the extensions' sections and tabs after their own", async () => {
  const Section = ({ context, entity, form }: SectionProps) => {
    const { marker } = context as unknown as MarkerContext;
    return <p>{`${entity?.id} ${marker.type} ${marker.run} ${marker.reached} ${form}`}</p>;
  };
  const Tab = ({ entity, context }: TabProps) => <p>{`${context.location}: ${JSON.stringify(entity)}`}</p>;
  const start = <StartInspector startNode={{ input_path: "_input/output.md", started_at: "2026-01-01T00:00:00Z", target_node_ids: ["coder"], input_images: [], input_files: [] }} runId="r1" nodeId="start" />;
  const end = <EndInspector endNode={{ id: "end", ports: [] }} runId="r1" reached />;
  const details = <TriggerDetailPanel trigger={trigger("t1", { attributes: { "test/by": "alice" } })} onSelectRun={own} />;
  const run = <PipelineInfoPanel run={RUN} pipeline={SHIP} onClose={own} initialTab="yaml" />;
  const show = async (ui: ReactNode, contributions: UiContribution[]) => {
    cleanup();
    resetExtensions();
    demo(contributions, { Section, Tab });
    const { container } = render(<App>{ui}</App>);
    await settle();
    return seen(container);
  };
  const sections = [at("marker/detail", "section", "end only", { component: "Section", when: { eq: ["marker.type", "end"] } }), at("marker/detail", "section", "broken", { component: "Boom" }), at("marker/detail", "section", "both", { component: "Section" })];
  const elsewhere = [at("node/detail", "tab", "elsewhere", { component: "Tab" })];
  const added = async (ui: ReactNode, contributions: UiContribution[]) => {
    const bare = await show(ui, elsewhere);
    const now = await show(ui, contributions);
    // Its own lines first, all of them, then the extensions'.
    return { kept: JSON.stringify(now.slice(0, bare.length)) === JSON.stringify(bare), added: now.slice(bare.length) };
  };
  expect({ start: await added(start, sections), end: await added(end, sections) }).toEqual({
    start: { kept: true, added: ["[<chevron-down> broken] <puzzle>Demo", "This element of the extension demo failed.", "[<chevron-down> both] <puzzle>Demo", "start start r1 true undefined"] },
    end: {
      kept: true,
      added: [
        "[<chevron-down> end only] <puzzle>Demo",
        "end end r1 true undefined",
        "[<chevron-down> broken] <puzzle>Demo",
        "This element of the extension demo failed.",
        "[<chevron-down> both] <puzzle>Demo",
        "end end r1 true undefined",
      ],
    },
  });
  const tabs = [at("trigger/detail", "tab", "Notes", { component: "Tab" }), at("run/detail", "tab", "Notes", { component: "Tab" }), at("run/detail", "tab", "Broken", { component: "Boom" })];
  const got: unknown[] = [];
  for (const [ui, own] of [[details, "Details"], [run, "YAML"]] as const) {
    await show(ui, elsewhere);
    const names = () => screen.queryAllByRole("tab").map((t) => `${t.ariaSelected === "true" ? "on " : ""}${t.textContent}`);
    const bare = names();
    await show(ui, tabs);
    const steps: unknown[] = [bare, names()];
    for (const name of ["Notes", own]) {
      fireEvent.click(screen.getByRole("tab", { name }));
      await settle();
      steps.push([names(), screen.queryByText(/detail: /)?.textContent ?? "the core's own"]);
    }
    got.push(steps);
  }
  expect(got).toEqual([
    [
      [],
      ["on Details", "Notes"],
      [["Details", "on Notes"], "trigger/detail: {\"kind\":\"trigger\",\"id\":\"t1\",\"name\":\"t1\",\"attributes\":{\"test/by\":\"alice\"}}"],
      [["on Details", "Notes"], "the core's own"],
    ],
    [
      ["Info", "Diff", "Repos", "Manager", "on YAML"],
      ["Info", "Diff", "Repos", "Manager", "on YAML", "Notes", "Broken"],
      [["Info", "Diff", "Repos", "Manager", "YAML", "on Notes", "Broken"], "run/detail: {\"kind\":\"run\",\"id\":\"r1\",\"attributes\":{\"test/by\":\"bob\"}}"],
      [["Info", "Diff", "Repos", "Manager", "on YAML", "Notes", "Broken"], "the core's own"],
    ],
  ]);
});

it("the Triggers list narrows by what extensions wrote on a Trigger, or on its Projet, until « Clear filters »", async () => {
  const By = ({ filter, setFilter, resource, label }: ListFilterProps) => <button title={label} onClick={() => setFilter({ ...filter, "test/by": "alice" })}>{`by alice, on a ${resource}: ${JSON.stringify(filter)}`}</button>;
  demo([at("triggers/filter", "list_filter", "Author", { component: "By" }), at("projects/filter", "list_filter", "Team", { component: "By" }), at("runs/filter", "list_filter", "Elsewhere", { component: "By" })], { By });
  const triggers = [trigger("one", { attributes: { "test/by": "alice" }, project_id: "p2" }), trigger("two", { attributes: { "test/by": "bob" } }), trigger("three"), trigger("four", { attributes: { "test/by": "alice" }, project_id: undefined })];
  const { container } = render(<App><TriggersListPanel triggers={triggers} projects={[PROJECT, OTHER]} selectedTriggerId={null} onSelectTrigger={nothing} onNewTrigger={nothing} onTriggersChanged={nothing} /></App>);
  await settle();
  const names = () => screen.queryAllByTestId("trigger-name").map((n) => n.textContent);
  const press = (name: RegExp | string) => fireEvent.click(screen.getByRole("button", { name }));
  const controls = [...container.querySelectorAll("[data-testid^=extension-filters-]")].flatMap((e) => seen(e, { titles: true }));
  const got: unknown[] = [controls, names()];
  for (const name of [/on a trigger/, /on a project/, "Clear filters", /on a project/]) {
    press(name);
    await settle();
    got.push([names(), screen.queryByText("No match") !== null]);
  }
  expect(got).toEqual([
    [
      "[by alice, on a trigger: {}]‹Author›",
      "Project‹These filters apply to the Project the items belong to› [by alice, on a project: {}]‹Team›",
      "Project‹These filters apply to the Project the items belong to›",
    ],
    ["one", "two", "three", "four"],
    [["one", "four"], false],
    [[], true],
    [["one", "two", "three", "four"], false],
    [["two", "three"], false],
  ]);
});
