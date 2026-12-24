import { fireEvent } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { table } from "../test/table";
import {
  beginSteps, canAdvance, canGoBack, confirmStep, copyBlockOf, currentStep, exitOf, goBack, markTidiedUp, needsConfirm, observeTour,
  recapIntroOf, recapOf, shouldTidyUp, skipStep, startTour, stepAsides, stepBody, stepNote, stepReadOnly, stepSoft, type TourRun,
} from "./tour";
import type { TourAppState, TourDef, TourObservation, TourStep } from "./tourDef";
import { blockerRects, placePopover } from "./tourPlacement";
import { installReadOnlyGuard, type ReadOnlyScope } from "./tourReadOnly";
import { relayWheel } from "./tourScroll";

const APP: TourAppState = {
  pipelineId: null, pipeline: null, prompts: {}, selection: { kind: "none", id: null, edgeIndex: null }, dirty: false, libraryPipelineIds: [],
  runCount: 0, runs: [], launchedRunId: null, myRun: null, activeRunId: null, archivedRunIds: [],
};

/** What the tour sees: `"#a #menu #field=typed"` is three elements, the last one holding a text. */
function screen(text: string, app = APP): TourObservation {
  const seen = new Map(text.split(" ").filter(Boolean).map((word) => [word.split("=")[0], word.split("=")[1] ?? null]));
  const read = (selector: string) => seen.get(selector) ?? null;
  return { app, baseline: APP, present: (selector) => seen.has(selector), value: read, text: read };
}

const step = (id: string, extra: Partial<TourStep> = {}): TourStep => ({ id, title: id, body: "", target: () => [`#${id}`], waitingFor: `the ${id}`, ...extra });
/** A step done once `marker` is on screen. */
const until = (marker: string, id: string, extra: Partial<TourStep> = {}) => step(id, { done: (o) => o.present(marker), ...extra });
const tourOf = (...steps: TourStep[]): TourDef => ({ id: "t", title: "T", blurb: "", minutes: 1, steps, recapIntro: "", recap: [] });
const INTRO = { title: "", body: "", footnote: "", prepare: [] };

/** The card as the reader sees it: the step, `[Next]` (`[next]` when greyed out), `[Previous]` when offered, and the clock of a missing target. */
function card(tour: TourDef, run: TourRun, o: TourObservation): string {
  if (run.phase !== "running") return run.phase + (run.failure ? ` ${run.failure.kind}` : "");
  const next = needsConfirm(tour, run, o) ? (canAdvance(tour, run, o) ? " [Next]" : " [next]") : "";
  return `${currentStep(tour, run)?.id}${next}${canGoBack(tour, run, o) ? " [Previous]" : ""}${run.missingSince === null ? "" : ` missing since ${run.missingSince}`}`;
}

const MOVES = { begin: beginSteps, next: confirmStep, previous: goBack, skip: skipStep };
type Move = [what: "start" | keyof typeof MOVES | number, screen: string, card: string];

/** Plays the tour. A number is the time of a look at the screen, with nothing pressed. */
function walk(tour: TourDef, moves: Move[]): TourRun {
  let run = startTour(tour, screen(moves[0][1]));
  const seen = moves.map(([what, text]): Move => {
    const o = screen(text);
    if (typeof what === "number") {
      run = observeTour(tour, run, o, what);
      // The same screen again soon changes nothing, or the whole layer would be drawn again ten times a second.
      const settled = observeTour(tour, run, o, what);
      expect(observeTour(tour, settled, o, what)).toBe(settled);
    } else if (what !== "start") run = MOVES[what](tour, run, o);
    return [what, text, card(tour, run, o)];
  });
  expect(seen).toEqual(moves);
  return run;
}

it("moves on when the gesture is seen, never on time, and lets the reader press Next where there is something to read", () => {
  walk(tourOf(until("#opened", "a", { targetTimeoutMs: null }), step("read")), [
    ["start", "#a", "a"], [3_600_000, "#a", "a"], ["next", "#a", "a"], ["skip", "#a", "a"],
    [3_600_100, "#a #opened", "read [Next] [Previous]"], [9_999_999, "#read", "read [Next]"], ["next", "#read", "finished"], [10_000_000, "", "finished"],
  ]);
  // The gesture makes its own target go away, which is no failure.
  walk(tourOf(until("#editor", "create"), step("b")), [["start", "#create", "create"], [0, "", "create missing since 0"], [60_000, "#editor", "b [Next] [Previous]"]]);
  // Typed text: Next opens once the field is filled, and the field may then leave the screen.
  const typed = step("name", { confirm: true, done: (o) => !!o.value("#name") });
  walk(tourOf(typed, step("b")), [
    ["start", "#name", "name [next]"], ["next", "#name", "name [next]"], [0, "#name=tester", "name [Next]"], [20_000, "#name=tester", "name [Next]"], ["next", "#name=tester", "b [Next] [Previous]"],
  ]);
  walk(tourOf(until("#typed", "name", { confirm: true })), [["start", "#name", "name [next]"], [0, "", "name [next] missing since 0"], [20_000, "#typed", "name [Next]"], [90_000, "#typed", "name [Next]"]]);
  // Already so on entry: still shown, and Next follows the reader who undoes it.
  walk(tourOf(until("#on", "isolated"), step("b")), [
    ["start", "#isolated #on", "isolated [Next]"], [5_000, "#isolated #on", "isolated [Next]"], [5_100, "#isolated", "isolated [next]"], ["next", "#isolated", "isolated [next]"],
    [5_200, "#isolated #on", "isolated [Next]"], ["next", "#isolated #on", "b [Next] [Previous]"],
  ]);
  // A wait slides on when all went well, and asks for Next when there is an accident to read.
  const wait = until("#ended", "wait", { confirm: (o) => o.present("#badly") });
  walk(tourOf(wait, step("b")), [["start", "#wait", "wait"], [10, "#wait #ended", "b [Next] [Previous]"]]);
  walk(tourOf(wait, step("b")), [["start", "#wait", "wait"], [10, "#wait #ended #badly", "wait [Next]"], ["next", "#wait #ended #badly", "b [Next] [Previous]"]]);
  // Skipping: only where the step allows it, and a wait skipped ends the tour.
  const optional = until("#done", "optional", { skippable: true });
  walk(tourOf(optional, step("b")), [["start", "#optional", "optional"], ["skip", "#optional", "b [Next] [Previous]"], ["skip", "#b", "b [Next]"]]);
  walk(tourOf({ ...optional, skipEndsTour: true }, step("b"), step("c")), [["start", "#optional", "optional"], ["skip", "#optional", "finished"]]);
  // The welcome card waits for Start.
  walk({ ...tourOf(step("a"), step("b")), intro: INTRO }, [
    ["start", "#a", "intro"], [99_999, "", "intro"], ["next", "#a", "intro"], ["skip", "#a", "intro"], ["previous", "#a", "intro"], ["begin", "#a", "a [Next]"], ["next", "#b", "b [Next]"], ["begin", "#b", "b [Next]"],
  ]);
});

it("stops with a reason when the target never comes or the app refuses", () => {
  const pair = until("#linked", "pair", { target: () => ["#one", "#two"], failureHint: "The pane was closed." });
  const missing = walk(tourOf(step("a"), pair), [
    ["start", "#a", "a [Next]"], ["next", "#one", "pair"], [0, "#one", "pair missing since 0"], [4_999, "#one", "pair missing since 0"], [5_000, "#one #two", "pair"],
    [6_000, "#two", "pair missing since 6000"], [10_999, "#two", "pair missing since 6000"], [11_000, "#two", "failed missing"],
    [12_000, "#one #two #linked", "failed missing"], ["skip", "#one #two", "failed missing"], ["next", "#linked", "failed missing"], ["previous", "#a", "failed missing"],
  ]);
  expect(missing.failure).toEqual({ kind: "missing", stepId: "pair", stepNumber: 2, total: 2, waitingFor: "the pair", hint: "The pane was closed." });
  walk(tourOf(step("a", { target: () => [], targetTimeoutMs: 15_000 })), [["start", "", "a [Next]"]]);
  walk(tourOf(until("#x", "a", { target: () => [], targetTimeoutMs: 15_000 })), [["start", "", "a"], [0, "", "a missing since 0"], [14_999, "", "a missing since 0"], [15_000, "", "failed missing"]]);
  walk(tourOf(until("#x", "a", { targetTimeoutMs: null })), [["start", "", "a"], [0, "", "a missing since 0"], [600_000, "", "a missing since 0"]]);

  // The app's own words win, even when the step looks done.
  const launch = until("#run", "launch", { refused: (o) => o.text("#error"), refusalTitle: "Not launched", refusalHint: () => "Install one.", failureHint: "never this" });
  const refused = walk(tourOf(launch, step("b")), [["start", "#launch", "launch"], [0, "#launch #run #error=no-harness", "failed refused"], [100, "#run", "failed refused"]]);
  expect(refused.failure).toEqual({ kind: "refused", stepId: "launch", stepNumber: 1, total: 2, waitingFor: "the launch", hint: "Install one.", reason: "no-harness", title: "Not launched" });
});

it("Previous shows the step before again, and never leads to a stop", () => {
  const two = (first: TourStep) => tourOf(first, step("b"));
  const create = two(until("#editor", "create"));
  walk(create, [
    ["start", "#create", "create"], ["previous", "#create", "create"], [0, "#editor", "b [Next] [Previous]"],
    // Its button is gone with the dialog, what it asked for is there: it stays, and Next leads back.
    ["previous", "#editor", "create [Next]"], [1_000, "#editor", "create [Next]"], [60_000, "#editor", "create [Next]"], ["next", "#editor", "b [Next] [Previous]"],
    // No longer done but on screen: the gesture is asked for again.
    ["previous", "#create", "create"], [61_000, "#create", "create"], [61_100, "#create #editor", "b [Next] [Previous]"],
    // Neither: nothing to go back to.
    ["previous", "#b", "b [Next]"], ["next", "#b", "finished"], ["previous", "#editor", "finished"],
  ]);
  walk(two(until("#editor", "name", { target: () => ["#field"], replayNeedsTarget: true })), [
    ["start", "#field", "name"], [0, "#editor", "b [Next]"], ["previous", "#editor", "b [Next]"], ["previous", "#editor #field", "name [Next]"],
  ]);
  walk(two(until("#linked", "pair", { target: () => ["#one", "#two"], skippable: true })), [
    ["start", "#one #two", "pair"], ["skip", "#one", "b [Next]"], ["previous", "#one", "b [Next]"], ["previous", "#one #two", "pair"], ["skip", "#one #two", "b [Next] [Previous]"],
  ]);
  walk(two(until("#run", "launch", { refused: (o) => o.text("#error") })), [
    ["start", "#launch", "launch"], [0, "#launch #run", "b [Next] [Previous]"], ["previous", "#launch #run #error=no", "b [Next]"],
  ]);
  const failed = walk(two(step("a", { done: () => false })), [["start", "", "a"], [0, "", "a missing since 0"], [5_000, "", "failed missing"]]);
  expect(canGoBack(two(step("a")), { ...failed, index: 1 }, screen("#a"))).toBe(false);
});

it("what the tour installed is put away once, at whichever exit", () => {
  const tour = { ...tourOf(step("a"), step("b", { done: () => false })), intro: INTRO, teardown: [{ id: "x", failureTitle: "", run: async () => {} }] };
  const intro = startTour(tour, screen(""));
  const first = beginSteps(tour, intro, screen("#a"));
  const second = confirmStep(tour, first, screen("#a"));
  const stopped = observeTour(tour, { ...second, missingSince: 0 }, screen(""), 5_000);
  const end = startTour({ ...tour, intro: undefined, steps: [] }, screen(""));
  const due = (run: TourRun, t: TourDef = tour) => [run.phase, exitOf(run), shouldTidyUp(t, run), shouldTidyUp(t, run, "quit")];
  expect([intro, first, second, stopped, end, markTidiedUp(end)].map((run) => due(run))).toEqual([
    ["intro", null, false, true], ["running", null, false, true], ["running", null, false, true],
    ["failed", "stopped", true, true], ["finished", "finish", true, true], ["finished", "finish", false, false],
  ]);
  expect([[], undefined].map((teardown) => due(end, { ...tour, teardown }))).toEqual(Array.from({ length: 2 }, () => ["finished", "finish", false, false]));
  // Nothing is left of another play when one starts.
  const fresh = { tourId: "t", index: 0, missingSince: null, satisfiedOnEntry: false, failure: null, observedApp: APP, tidiedUp: false };
  expect([intro, first]).toEqual([{ ...fresh, phase: "intro" }, { ...fresh, phase: "running" }]);
  // The end card tells what was seen when the last step ended.
  const app = { ...APP, runCount: 3 };
  expect(confirmStep(tourOf(step("a")), startTour(tourOf(step("a")), screen("")), screen("#a", app)).observedApp).toBe(app);
});

it("a step's texts and lit areas follow what is on screen", () => {
  const bubble = { target: "#prompt", text: "The Run's input." };
  const all = (s: TourStep, text: string) => [stepBody(s, screen(text)), stepNote(s, screen(text)), stepSoft(s, screen(text)), stepReadOnly(s, screen(text)), stepAsides(s, screen(text)), copyBlockOf(s)];
  const open = (o: TourObservation) => o.present("#panel");
  const moving = until("#panel", "a", { body: (o) => (open(o) ? "read" : "click"), note: (o) => (open(o) ? "note" : null), soft: open, readOnly: (o) => (open(o) ? ["#panel"] : []), asides: () => [bubble], copyBlock: () => "name-k3x9" });
  expect([
    all(moving, ""), all(moving, "#panel"),
    all(step("read", { body: "b", note: "n", soft: true, asides: () => [bubble], copyBlock: "paste" }), ""), all(step("bare", { copyBlock: "" }), "#panel"),
  ]).toEqual([
    ["click", null, false, [], [], "name-k3x9"], ["read", "note", true, ["#panel"], [bubble], "name-k3x9"],
    ["b", "n", true, [], [bubble], "paste"], ["", null, false, [], [], null],
  ]);
  const said = [{ label: "Runs", text: "3" }];
  const ends = [{ ...tourOf(), recapIntro: "Done", recap: said }, { ...tourOf(), recapIntro: (app: TourAppState) => `${app.runCount} runs`, recap: (app: TourAppState) => [{ label: "Runs", text: `${app.runCount}` }] }];
  expect(ends.map((tour) => [recapIntroOf(tour, { ...APP, runCount: 3 }), recapOf(tour, { ...APP, runCount: 3 })])).toEqual([["Done", said], ["3 runs", said]]);
});

/** `"left,top widthxheight"`. */
const box = (text: string) => {
  const [left, top, width, height] = text.split(/[ ,x]/).map(Number);
  return { left, top, width, height };
};

it("the card sits beside the lit area and inside the window, and the dim covers the rest without overlap", () => {
  const card = { width: 260, height: 160 };
  table<string | null, string>(
    {
      "on the right, level with the middle": ["100,300 80x40", "right 192,240"],
      "just enough room on the right": ["100,300 620x40", "right 732,240"], "one pixel short": ["100,300 621x40", "bottom 280.5,352"],
      "on the left": ["900,300 60x40", "left 628,240"], "below": ["0,40 1000x60", "bottom 370,112"], "above": ["0,500 1000x190", "top 370,328"],
      "no room anywhere": ["0,0 1000x700", "top 370,8"],
      "just enough room on the left": ["280,300 640x40", "left 8,240"], "one pixel short there": ["279,300 641x40", "bottom 469.5,352"],
      "just enough room below": ["0,40 1000x480", "bottom 370,532"], "one pixel short below": ["0,40 1000x481", "top 370,8"],
      "wider than the window, to the right": ["200,100 2000x40", "bottom 732,152"], "to the left": ["-500,100 1229x40", "bottom 8,152"], "a target scrolled off the top": ["0,-50 40x20", "right 52,8"], "off the bottom": ["10,690 40x20", "right 62,532"],
      "off the left": ["-80,300 40x20", "right 8,230"], "nothing lit: in the middle": [null, "bottom 370,270"],
    },
    (hole) => {
      const at = placePopover(hole === null ? null : box(hole), card, { width: 1000, height: 700 });
      return `${at.side} ${at.left},${at.top}`;
    },
  );
  expect(placePopover(null, card, { width: 200, height: 100 })).toEqual({ top: 8, left: 8, side: "bottom" });
  table<string[], string[]>(
    {
      "nothing lit": [[], ["0,0 1000x600"]],
      "a side panel": [["700,0 300x600"], ["0,0 700x600"]],
      "a card and a side panel": [["200,100 120x60", "700,0 300x600"], ["0,0 200x600", "200,0 120x100", "200,160 120x440", "320,0 380x600"]],
      "two areas one over the other": [["100,100 200x200", "250,150 200x100"], ["0,0 100x600", "100,0 200x100", "100,300 200x300", "300,0 150x150", "300,250 150x350", "450,0 550x600"]],
      "one above the other": [["100,300 50x50", "100,100 50x50"], ["0,0 100x600", "100,0 50x100", "100,150 50x150", "100,350 50x250", "150,0 850x600"]],
      "running off the window": [["-50,-50 100x100"], ["0,50 50x550", "50,0 950x600"]],
      "an empty area": [["100,100 0x50"], ["0,0 1000x600"]],
    },
    (areas) => blockerRects(areas.map(box), { width: 1000, height: 600 }).map((r) => `${r.left},${r.top} ${r.width}x${r.height}`),
  );
});

afterEach(() => {
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

it("a panel shown read-only can be explored, never changed", async () => {
  document.body.innerHTML = `
    <aside>
      <button role="tab">Edit</button><button aria-expanded="false">Fold</button><button aria-expanded="false" aria-haspopup="menu">Menu</button>
      <button>Save</button><button id="explore">Terminal</button><button id="target">code</button>
      <textarea>original</textarea><input value="implementer" /><label><input type="checkbox" />isolated</label>
      <select><option>eq</option><option>ne</option></select><div contenteditable="true">body</div>
    </aside>
    <button>Elsewhere</button><textarea id="free">free</textarea>`;
  const get = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const clicked: string[] = [];
  const buttons = [...document.querySelectorAll("button")];
  for (const button of buttons) button.addEventListener("click", () => clicked.push(button.textContent!));
  const fields = () => [...document.querySelectorAll<HTMLInputElement>("textarea, input:not([type])")].map((field) => field.value);
  const user = userEvent.setup();
  const tryAll = async () => {
    clicked.length = 0;
    for (const button of buttons) await user.click(button);
    for (const field of ["[contenteditable]", "aside textarea", "aside input", "#free"]) await user.type(get(field), "!");
    await user.click(get("label"));
    return { clicked: [...clicked], fields: fields(), rich: get("[contenteditable]").textContent, ticked: get<HTMLInputElement>("[type=checkbox]").checked };
  };

  let scope: ReadOnlyScope | null = { regions: [get("aside")], open: [get("#target")], explore: ["#explore", "not a [selector"] };
  const uninstall = installReadOnlyGuard(() => scope);
  expect(await tryAll()).toEqual({ clicked: ["Edit", "Fold", "Terminal", "code", "Elsewhere"], fields: ["original", "implementer", "free!"], rich: "body", ticked: false });
  await user.click(get("aside input"));
  expect(document.activeElement).not.toBe(get("aside input"));

  /** Is the event let through? */
  const passes = (selector: string, type: string, init: object = {}) => {
    const event = type === "keydown" ? new KeyboardEvent(type, { bubbles: true, cancelable: true, ...init }) : new Event(type, { bubbles: true, cancelable: true });
    return fireEvent(get(selector), event);
  };
  const keys = [{ key: "ArrowLeft" }, { key: "End" }, { key: "Tab" }, { key: "Escape" }, { key: "c", ctrlKey: true }, { key: "A", metaKey: true }, { key: "v", ctrlKey: true }, { key: "x", ctrlKey: true }, { key: "a" }, { key: "Backspace" }, { key: "Enter" }, { key: " " }];
  const through = (selector: string) => keys.filter((init) => passes(selector, "keydown", init)).map((init) => init.key);
  expect({ text: through("aside textarea"), list: through("select"), save: through("aside button:nth-of-type(4)"), tab: through("[role=tab]"), free: through("#free").length }).toEqual({
    text: ["ArrowLeft", "End", "Tab", "Escape", "c", "A"], list: ["Tab", "Escape"], save: keys.map((init) => init.key).filter((key) => key !== "Enter" && key !== " "), tab: keys.map((init) => init.key), free: keys.length,
  });
  const events = ["pointerdown", "mousedown", "pointerup", "mouseup", "click", "dblclick", "auxclick", "beforeinput", "paste", "cut", "drop", "wheel"];
  const allowed = (selector: string) => events.filter((type) => passes(selector, type));
  // The panel itself, between its controls, has nothing to change.
  expect([allowed("aside textarea"), allowed("select"), allowed("#target"), allowed("#free"), allowed("aside")]).toEqual([["wheel"], ["wheel"], events, events, events]);

  // A drop or a key can reach a bare text, or the page itself.
  const onto = (target: Node, event: Event) => fireEvent(target, event);
  const drop = () => new Event("drop", { bubbles: true, cancelable: true });
  expect([onto(get("[contenteditable]").firstChild!, drop()), onto(get("body > button").firstChild!, drop()), onto(document, drop()), onto(document, new KeyboardEvent("keydown", { key: "a", cancelable: true }))]).toEqual([false, true, true, true]);

  scope = null;
  const everything = { clicked: buttons.map((button) => button.textContent), rich: "!body", ticked: true };
  expect(await tryAll()).toMatchObject({ ...everything, fields: ["original!", "implementer!", "free!!"] });
  scope = { regions: [get("aside")], open: [], explore: [] };
  uninstall();
  expect(await tryAll()).toMatchObject({ clicked: everything.clicked, fields: ["original!!", "implementer!!", "free!!!"] });
});

it("the wheel over the dim scrolls the app beneath it", () => {
  document.body.innerHTML = `<div id="dim"><i></i></div><section style="overflow-y: auto; overflow-x: hidden"><div id="fits" style="overflow-x: auto; overflow-y: auto"><label></label></div><div id="cut" style="overflow-x: hidden; overflow-y: clip"><em></em></div></section><nav style="overflow-x: scroll"></nav><p></p>`;
  const get = (selector: string) => document.querySelector(selector)!;
  const size = (selector: string, width: [number, number], height: [number, number]) =>
    Object.entries({ clientWidth: width[0], scrollWidth: width[1], clientHeight: height[0], scrollHeight: height[1] }).forEach(([key, value]) => Object.defineProperty(get(selector), key, { value }));
  size("section", [300, 900], [100, 4_000]);
  size("#fits", [300, 300], [100, 100]);
  size("nav", [300, 900], [40, 60]);
  size("#cut", [300, 900], [100, 4_000]); // cut, not scrolled
  let under: string[] = [];
  document.elementsFromPoint = () => under.map(get);
  const wheel = (elements: string[], init: WheelEventInit) => {
    under = elements;
    return relayWheel(get("#dim"), new WheelEvent("wheel", init));
  };
  const scrolled = () => [get("section").scrollLeft, get("section").scrollTop];
  const row = ["i", "#dim", "label", "#fits", "section"];
  expect(wheel(row, { deltaX: 3, deltaY: 120 })).toBe(get("section"));
  expect(scrolled()).toEqual([3, 120]);
  expect(wheel(["em"], {})).toBe(get("section"));
  wheel(row, { deltaX: 1, deltaY: 3, deltaMode: 1 });
  expect(scrolled()).toEqual([19, 168]);
  wheel(row, { deltaX: 1, deltaY: -1, deltaMode: 2 });
  expect(scrolled()).toEqual([319, 68]);
  expect(wheel(["i", "#dim", "p"], { deltaY: 10 })).toBe(document.scrollingElement ?? document.documentElement);
  expect(wheel(["i", "#dim"], { deltaY: 10 })).toBeNull();
  // A strip that only scrolls sideways.
  expect([wheel(["nav"], { deltaX: 30 }), get("nav").scrollLeft]).toEqual([get("nav"), 30]);
  expect(scrolled()).toEqual([319, 68]);
});
