import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { registerCanvasReveal } from "../../lib/canvasReveal";
import type { TourObservation, TourStep } from "../../lib/tourDef";
import { useEditStore } from "../../pipeline/store/editStore";
import { noteArchived, resetArchivedSinceLoad } from "../../run/store/runsList/archivedSinceLoad";
import { table } from "../../test/table";
import { rectOf, sameAsides, sameRect, sameRects, union, visible } from "./tourGeometry";
import { clearLit, LIT_ATTR, markLit } from "./tourLitMark";
import { observation, readTourAppState, type TourRunDetailInput } from "./tourObservation";
import { resolvePanels } from "./tourPanels";
import { cutOff, revealTargets } from "./tourReveal";

/** Every element with a `data-box="left,top widthxheight"` is laid out there, the others nowhere. */
beforeEach(() => {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const [x, y, width, height] = (this.getAttribute("data-box") ?? "0,0 0x0").split(/[ ,x]/).map(Number);
    return new DOMRect(x, y, width, height);
  });
});
afterEach(() => {
  clearLit();
  resetArchivedSinceLoad();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  useEditStore.setState({ openTabs: [], activeTabId: null, pipelines: [], selection: { kind: "none", id: null } });
});
const get = (selector: string) => document.querySelector(selector)!;
const box = (text: string) => {
  const [left, top, width, height] = text.split(/[ ,x]/).map(Number);
  return { left, top, width, height };
};

it("the tour reads its own Run on an instance where others launch theirs, and what is open in the editor", () => {
  const mine = { run_id: "mine", name: " my-first-run ", pipeline_name: "tutorial-interactive", status: "running" };
  const theirs = { run_id: "theirs", name: "" };
  const detail = (run_id: string, more: Partial<TourRunDetailInput> = {}): TourRunDetailInput => ({
    run_id,
    nodes: {
      b: { node_id: "b", status: "completed", iter: 2, iterations: [{ iter: 1, completion_released: true }, { iter: 2 }] },
      a: { node_id: "a", status: "running", iter: 1, iterations: [{ iter: 1, completion_released: true }] },
    },
    node_defs: [{ id: "s", node_type: "start" }, { id: "a", name: "assistant", node_type: "agent" }, { id: "b", name: " ", node_type: "script" }],
    ...more,
  });
  const nodes = [{ id: "a", name: "assistant", type: "agent", status: "running", released: true }, { id: "b", name: "b", type: "script", status: "completed", released: false }];
  table<Parameters<typeof readTourAppState>, unknown>(
    {
      "launched, a newer one above it": [[[theirs, mine], null, "mine"], { id: "mine", name: "my-first-run", nodes: [] }],
      "nothing launched from here": [[[theirs, mine]], null],
      "launched, not in the list yet": [[[theirs], null, "mine"], { id: "mine", name: "mine", nodes: [] }],
      "open": [[[mine], detail("mine"), "mine"], { id: "mine", name: "my-first-run", nodes }],
      "somebody else's is open": [[[mine], detail("theirs"), "mine"], { id: "mine", name: "my-first-run", nodes: [] }],
      "open, its nodes not described": [[[mine], detail("mine", { node_defs: undefined }), "mine"], { id: "mine", name: "my-first-run", nodes: [{ ...nodes[1], type: "agent" }, { ...nodes[0], name: "a" }] }],
    },
    (at) => readTourAppState(...at).myRun,
  );
  const nothing = {
    pipelineId: null, pipeline: null, prompts: {}, selection: { kind: "none", id: null, edgeIndex: null }, dirty: false, libraryPipelineIds: [], runCount: 0, runs: [],
    launchedRunId: null, myRun: null, activeRunId: null, archivedRunIds: [],
  };
  expect(readTourAppState([])).toEqual(nothing);
  const pipeline = { name: "p" };
  useEditStore.setState({
    openTabs: [{ id: "other" }, { id: "run-mine", runId: "mine", pipeline, prompts: { a: "Go." }, dirty: true }] as never, activeTabId: "run-mine",
    pipelines: [{ id: "x" }, { id: "y" }] as never, selection: { kind: "edge", id: null, edgeIndex: 2 },
  });
  // A Run the daemon said archived has left the list.
  noteArchived("gone");
  noteArchived("gone");
  expect(readTourAppState([theirs, mine], null, "mine")).toEqual({
    pipelineId: "run-mine", pipeline, prompts: { a: "Go." }, selection: { kind: "edge", id: null, edgeIndex: 2 }, dirty: true, libraryPipelineIds: ["x", "y"], runCount: 2,
    runs: [{ id: "theirs", name: "theirs", pipeline: "", status: "" }, { id: "mine", name: "my-first-run", pipeline: "tutorial-interactive", status: "running" }],
    launchedRunId: "mine", myRun: { id: "mine", name: "my-first-run", nodes: [] }, activeRunId: "mine", archivedRunIds: ["gone"],
  });
});

it("what the tour sees of the page: what is laid out, what a field holds, what a sentence says", () => {
  document.body.innerHTML = `<p id="said" data-box="0,0 9x9"> Refused </p><p id="blank" data-box="0,0 9x9"> </p><p id="hidden">Hidden</p><p id="flat" data-box="0,0 9x0">Flat</p>
    <input id="field" value="typed"><textarea id="area">long</textarea><svg><path id="wire" data-box="0,0 40x0"/><path id="dot"/><path id="up" data-box="0,0 0x40"/></svg>`;
  const o = observation([], null, null, readTourAppState([{ run_id: "r" }]));
  const see = (...selectors: string[]) => Object.fromEntries(selectors.map((s) => [s, [o.present(s), o.value(s), o.text(s)]]));
  const seen = see("#said", "#blank", "#hidden", "#flat", "#field", "#area", "#wire", "#dot", "#up", "#nowhere", "not a [selector");
  expect(seen).toEqual({
    "#said": [true, null, "Refused"],
    "#blank": [true, null, null],
    "#hidden": [false, null, null],
    "#flat": [false, null, null],
    "#field": [false, "typed", null],
    "#area": [false, "long", null],
    "#wire": [true, null, null],
    "#dot": [false, null, null],
    "#up": [true, null, null],
    "#nowhere": [false, null, null],
    "not a [selector": [false, null, null],
  });
  expect([o.app.runCount, o.baseline.runCount]).toEqual([0, 1]);
});

it("the lit area holds every target, a little wider, and is drawn again only when it moved by half a pixel", () => {
  expect(union([], 6)).toBeNull();
  expect(union([box("100,100 50x20"), box("120,40 10x10"), box("90,110 5x40")], 6)).toEqual(box("84,34 72x122"));
  document.body.innerHTML = `<b data-box="1,2 3x4"></b>`;
  expect([rectOf(get("b")), visible(null)]).toEqual([box("1,2 3x4"), false]);
  const at = box("10,10 10x10");
  table(
    {
      itself: [box("10,10 10x10"), true], "less than half a pixel": [box("10.4,9.6 10.4x9.6"), true], none: [null, false],
      left: [box("10.5,10 10x10"), false], top: [box("10,9.5 10x10"), false], width: [box("10,10 10.5x10"), false], height: [box("10,10 10x9.5"), false],
    },
    (other) => {
      const aside = { target: "#a", text: "t", rect: at };
      const same = sameRect(at, other);
      expect([sameRect(other, at), sameRects([at, at], [at, other!]), sameAsides([aside], [{ ...aside, rect: other! }])]).toEqual([same, same, same]);
      return same;
    },
  );
  const note = { target: "#a", text: "t", rect: at };
  expect([sameRect(null, null), sameRects([], []), sameRects([at], []), sameAsides([note], []), sameAsides([note], [{ ...note, text: "u" }]), sameAsides([note], [{ ...note, target: "#b" }])]).toEqual([true, true, false, false, false, false]);
});

it("marks what it lights, and only it, so that what shows on hover is drawn", () => {
  document.body.innerHTML = "<i></i><b></b><u></u>";
  const lit = (...selectors: string[]) => {
    markLit(selectors.map(get));
    return [...document.querySelectorAll(`[${LIT_ATTR}]`)].map((el) => el.localName);
  };
  expect([lit("i", "b"), lit("b", "u"), lit("b"), lit()]).toEqual([["i", "b"], ["b", "u"], ["b"], []]);
  markLit([get("i")]);
  clearLit();
  expect(get("i").hasAttribute(LIT_ATTR)).toBe(false);
});

it("brings a target into view when the window or a pane cuts it, on both axes, and asks the canvas for its cards", () => {
  const [w, h] = [window.innerWidth, window.innerHeight];
  const cut = (at: string, pane = "", style = "") => {
    document.body.innerHTML = `<div data-box="${pane || "0,0 0x0"}" style="${style}"><p><button data-box="${at}"></button></p></div>`;
    return cutOff(get("button"));
  };
  table(
    {
      "well inside": [["100,100 20x20"], false],
      "on the edges": [[`0,0 ${w}x${h}`], false],
      "past the right edge": [[`${w - 8},100 20x20`], true], "past the bottom": [[`100,${h - 8} 20x20`], true], "past the left": [["-8,100 20x20"], true], "past the top": [["100,-8 20x20"], true],
      "past a pane that scrolls": [["10,190 20x20", "0,0 300x200", "overflow-y: auto"], true],
      "past one that hides": [["290,10 20x20", "0,0 300x200", "overflow-x: hidden"], true], "past one that clips": [["290,10 20x20", "0,0 300x200", "overflow: clip"], true], "past one that always scrolls": [["290,10 20x20", "0,0 300x200", "overflow: scroll"], true],
      "inside it": [["10,10 20x20", "0,0 300x200", "overflow: auto"], false],
      "past a box that lets it out": [["290,10 20x20", "0,0 300x200", "overflow: visible"], false],
    } as Record<string, [[string, string?, string?], boolean]>,
    (at) => cut(...at),
  );

  const scrolled: unknown[] = [];
  Object.assign(Element.prototype, { scrollIntoView(this: Element, options: unknown) { scrolled.push([this.id, options]); } });
  const cards: string[][] = [];
  const off = registerCanvasReveal((ids) => cards.push([...ids]));
  try {
    document.body.innerHTML = `<button id="whole" data-box="100,100 20x20"></button><button id="cut" data-box="${w - 8},100 20x20"></button>
      <div class="react-flow__node" data-id="tester"><i id="in"></i></div><div class="react-flow__node" data-id="end" id="end"></div>`;
    revealTargets([]);
    revealTargets([get("#whole"), get("#cut")]);
    expect([scrolled, cards]).toEqual([[], []]);
    revealTargets([get("#cut"), get("#whole")]);
    expect(scrolled.splice(0)).toEqual([["cut", { block: "center", inline: "nearest", behavior: "smooth" }]]);
    revealTargets([get("#in"), get("#end"), get("#in"), get("#cut")]);
    expect([scrolled, cards]).toEqual([[], [["tester", "end"]]]);
  } finally {
    off();
    Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  }
});

it("a step lights the panels it opens read-only, but its own target, with a note on each thing it names", () => {
  document.body.innerHTML = `<aside data-box="700,0 300x600"></aside><b data-box="1,1 9x9"></b><i></i>`;
  const step = (extra: Partial<TourStep>): TourStep => ({ id: "s", title: "", body: "", target: () => [], waitingFor: "", ...extra });
  const seen = (extra: Partial<TourStep>) => resolvePanels(step(extra), {} as TourObservation, [get("b")]);
  expect(seen({ readOnly: () => ["aside", "i", "nowhere", "not a [selector"], explore: ["#tab"], asides: () => [{ target: "b", text: "This." }, { target: "i", text: "Hidden." }] })).toEqual({
    lit: [box("700,0 300x600")], asides: [{ target: "b", text: "This.", rect: box("1,1 9x9") }], guard: { regions: [get("aside")], open: [get("b")], explore: ["#tab"] },
  });
  expect(seen({ readOnly: () => ["aside"] }).guard?.explore).toEqual([]);
  expect(seen({ readOnly: () => ["i"] })).toEqual({ lit: [], asides: [], guard: null });
});
