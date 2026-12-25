import { useEffect, useState } from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useTour } from "../hooks/useTour";
import { registerTransientOverlay } from "../lib/overlays";
import type { TourDef, TourObservation, TourStep } from "../lib/tourDef";
import { loadToursDone } from "../lib/tourMemory";
import { registerCanvasReveal } from "../lib/canvasReveal";
import { firstRunName } from "../lib/tours/firstRunPreparation";
import { hint } from "../test/hands";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step as ranOnce } from "../test/runs";
import { closeShell, openShell } from "../test/shell";
import { held } from "../test/workspaceDaemon";
import { at, click, look, press, settle, shown, type } from "../test/steps";
import TourHost from "./tour/TourHost";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The tours: what is lit, what the card says, how one goes on, back and out. */

/** Where each thing is on the page, `[left, top, width, height]`; what is not there has no size. */
const PLACES: Record<string, [number, number, number, number]> = {
  open: [100, 50, 80, 20], panel: [400, 100, 300, 200], field: [420, 120, 200, 30], save: [420, 260, 60, 20], menu: [100, 80, 120, 90], entry: [110, 90, 100, 20],
};
const rect = (el: Element) => {
  const [x, y, width, height] = PLACES[el.id] ?? [0, 0, el.closest("[data-testid=projecteur]") ? 10 : 0, el.closest("[data-testid=projecteur]") ? 10 : 0];
  return { x, y, width, height, left: x, top: y, right: x + width, bottom: y + height, toJSON: () => null } as DOMRect;
};

const ship = flow([node("a")], [], { name: "ship" });
const step = (id: string, over: Partial<TourStep> = {}): TourStep => ({ id, title: `Step ${id}`, body: `What \`${id}\` is for.`, target: () => ["#open"], waitingFor: `the ${id}`, ...over });
const opened = (o: TourObservation) => o.present("#panel");
const tour = (steps: TourStep[], over: Partial<TourDef> = {}): TourDef => ({ id: "first-pipeline", title: "First pipeline", blurb: "Build one.", minutes: 3, recapIntro: "You built `ship`.", recap: [{ label: "writer", text: "writes `out`" }], steps, ...over });

function Page({ first, rest = [] }: { first: TourDef; rest?: TourDef[] }) {
  const [runs, setRuns] = useState([{ run_id: "r0", name: "older" }]);
  const [mine, setMine] = useState<string | null>(null);
  const controller = useTour(runs, null, mine);
  const launched = (id: string, name: string) => setRuns([{ run_id: id, name }, ...runs]);
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("original");
  const [saved, setSaved] = useState(0);
  const [tutorials, setTutorials] = useState(false);
  const [over, setOver] = useState(false);
  // It holds what a later step points at: it only goes once a step points elsewhere.
  useEffect(() => (over ? registerTransientOverlay(() => setOver(false), () => document.getElementById("menu")) : undefined), [over]);
  return (
    <>
      <button id="start" data-testid="start" onClick={() => controller.start(first, rest)}>start</button>
      <button id="open" data-testid="open" onClick={() => setOpen(!open)}>open</button>
      <button id="cover" data-testid="cover" onClick={() => setOver(true)}>cover</button>
      {open && (
        <div id="panel">
          <input id="field" data-testid="field" value={text} onChange={(e) => setText(e.target.value)} />
          <button id="save" data-testid="save" onClick={() => setSaved(saved + 1)}>save</button>
          <p data-testid="saved">{saved}</p>
        </div>
      )}
      {over && <div id="menu" role="menu" data-testid="window"><button id="entry" data-testid="entry">an entry</button></div>}
      <button data-testid="another" onClick={() => launched("r1", "my-first-run-zzzz")}>another person launches</button>
      <button data-testid="launch" onClick={() => (launched("r2", firstRunName()), setMine("r2"))}>launch</button>
      {tutorials && <p data-testid="tutorials">the tutorials</p>}
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => setTutorials(true)} />
    </>
  );
}
beforeEach(() => {
  vi.useFakeTimers({ now: Date.parse("2026-12-23T10:00:00Z") });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return rect(this);
  });
  vi.stubGlobal("innerWidth", 1000);
  vi.stubGlobal("innerHeight", 600);
});
afterEach(async () => {
  await closeShell();
  cleanup();
  localStorage.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
const start = async (first: TourDef, rest: TourDef[] = []) => {
  render(<Page first={first} rest={rest} />);
  await click("start");
  await settle(300);
};
const CARDS = ["tour-popover", "tour-intro-card", "tour-end-card", "tour-failed-card", "tour-quit-notice"];
/** The card on screen, whole. */
const card = () => CARDS.filter(shown).flatMap((id) => look(id)!);
/** What is lit and what is dimmed, `left,top width×height`. */
const light = () => [...document.querySelectorAll<HTMLElement>("[data-testid=projecteur] > [data-testid^=projecteur-]")].map((el) => {
  const px = (v: string) => v.replace("px", "") || "-";
  const s = el.style;
  return `${el.dataset.testid!.replace("projecteur-", "")} ${px(s.left)},${px(s.top)} ${px(s.width)}x${px(s.height)}${/blocker/.test(el.dataset.testid!) ? (/bg-dim-soft$/.test(el.className) ? " soft" : /bg-dim$/.test(el.className) ? "" : " not dimmed") : ""}`;
});
/** How far the bar under the card has come. */
const bar = () => document.querySelector<HTMLElement>("[data-testid=tour-popover] .tr-prog > span")!.style.width;
const next = async (gesture: Promise<unknown>) => (await gesture, await settle(300), card());

it("leads through a page gesture by gesture, and says at the end what was seen", async () => {
  const tidied: string[] = [];
  const seen: unknown[] = [];
  await start(tour([
    step("open", { done: opened, advanceHint: "Click open", note: "It takes a second." }),
    step("read", { target: () => ["#panel"], confirm: true, copyBlock: "npm test", skippable: true, illustration: { kind: "rows", rows: [{ status: "completed", label: "Yesterday" }, { status: "running", label: "Now" }] } }),
    step("write", { target: () => ["#field"], done: (o) => o.value("#field") === "done", waitingNote: "Waiting for the word", confirm: true, checklist: (o) => [{ label: "a word typed", done: o.value("#field") !== "original" }, { label: "the right one", done: o.value("#field") === "done", note: "Type done", badge: "wrong" }] }),
    step("last", { target: () => ["#save"], body: (o) => `The field says ${o.value("#field")}.`, confirm: true }),
  ], { teardown: [{ id: "t", failureTitle: "Not tidied", run: async () => void tidied.push("tidied") }] }));
  seen.push(card(), light(), bar());
  // Read aloud as one block, by its name.
  expect(screen.getByRole("group", { name: "First pipeline · step 1 of 4" })).toBe(at("tour-popover"));
  // The step waits for its gesture: the arrow key does not pass it.
  await press("ArrowRight");
  await settle(300);
  seen.push(at("tour-popover").dataset.step);
  seen.push(await next(click("open")), light(), bar());
  const copied = vi.fn(async () => {});
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: copied } });
  await click("tour-copy");
  seen.push(look("tour-copy"), copied.mock.calls);
  at("field").focus();
  seen.push(fireEvent.mouseDown(at("tour-copy")));
  // A press on the card leaves the focus where it is, and a double click counts once.
  at("field").focus();
  seen.push(fireEvent.mouseDown(at("tour-next")), document.activeElement === at("field"));
  fireEvent.click(at("tour-next"), { detail: 1 });
  fireEvent.click(at("tour-next"), { detail: 2 });
  await settle(300);
  seen.push(card());
  // What is done is told by its colour too.
  const ticked = () => [...document.querySelectorAll<HTMLElement>(".tr-check li")].map((li) => li.dataset.done);
  const ticks = [ticked()];
  seen.push(await next(type("field", "almost")));
  ticks.push(ticked());
  seen.push(await next(type("field", "done")));
  ticks.push(ticked());
  expect(ticks).toEqual([["false", "false"], ["true", "false"], ["true", "true"]]);
  seen.push(await next(click("tour-next")), tidied.length);
  seen.push(await next(click("tour-next")), light(), tidied, loadToursDone());
  await click("tour-finish");
  await settle(300);
  seen.push(card(), tidied, loadToursDone());
  expect(seen).toEqual([
    ["First pipeline 1/4 [<x> Quit tour]", "Step open", "What open is for.", "It takes a second.", "Click open"],
    ["blocker-top 0,0 -x44", "blocker-bottom 0,76 -x-", "blocker-left 0,44 94x32", "blocker-right 186,44 -x32", "hole 94,44 92x32"],
    "25%",
    "open",
    [
      "First pipeline 2/4 [<x> Quit tour]",
      "Step read",
      "What read is for.",
      "<circle-check: Completed> Yesterday",
      "<loader-circle: Running> Now",
      "npm test [<copy> Copy the block]",
      "[<chevron-left>Previous] [Skip] [Next]‹Next (→)›",
    ],
    ["blocker-top 0,0 -x94", "blocker-bottom 0,306 -x-", "blocker-left 0,94 394x212", "blocker-right 706,94 -x212", "hole 394,94 312x212"],
    "50%",
    ["[<check> Copied]"],
    [["npm test"]],
    false,
    false,
    true,
    [
      "First pipeline 3/4 [<x> Quit tour]",
      "Step write",
      "What write is for.",
      "<circle> a word typed",
      "<circle> the right one wrong Type done",
      "<loader-circle>Waiting for the word",
      "[<chevron-left>Previous] [off Next]‹Next (→)›",
    ],
    [
      "First pipeline 3/4 [<x> Quit tour]",
      "Step write",
      "What write is for.",
      "<check> a word typed",
      "<circle> the right one wrong Type done",
      "<loader-circle>Waiting for the word",
      "[<chevron-left>Previous] [off Next]‹Next (→)›",
    ],
    [
      "First pipeline 3/4 [<x> Quit tour]",
      "Step write",
      "What write is for.",
      "<check> a word typed",
      "<check> the right one wrong Type done",
      "[<chevron-left>Previous] [Next]‹Next (→)›",
    ],
    ["First pipeline 4/4 [<x> Quit tour]", "Step last", "The field says done.", "[<chevron-left>Previous] [Next]‹Next (→)›"],
    0,
    [
      "<circle-check>",
      "First pipeline · done‹You built ship.›",
      "writer‹writer› writes out",
      "Other tours",
      "[<play> Overview Canvas, panels, nodes, edges, Triggers. No agent needed. ~4 min]‹Canvas, panels, nodes, edges, Triggers. No agent needed.› [<play> First run Fill New Run step by step, launch on a throwaway repository. ~4 min]‹Fill New Run step by step, launch on a throwaway repository.›",
      "[Finish]",
    ],
    ["blocker-all -,- -x-"],
    ["tidied"],
    {  },
    [],
    ["tidied"],
    { "first-pipeline": "2026-12-23T10:00:02.400Z" },
  ]);
});

it("goes back a step whose screen is still there, from the card or the arrow keys", async () => {
  const seen: unknown[] = [];
  const steps = (o: Partial<TourStep> = {}) => [step("one", { confirm: true }), step("two", { target: () => ["#open"], confirm: true, ...o }), step("three", { target: () => ["#panel"], confirm: true, done: opened }), step("four", { confirm: true })];
  await start(tour(steps()));
  const now = () => (shown("tour-popover") ? `${at("tour-popover").dataset.step} ${look("tour-popover")!.at(-1)}` : CARDS.find(shown));
  const go = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, now()]));
  await go("at the start", Promise.resolve());
  await go("←, on the first", press("ArrowLeft"));
  await go("→", press("ArrowRight"));
  seen.push(await hint(at("tour-back")));
  await go("Previous", click("tour-back"));
  // Two clicks of one hand are one.
  const button = at("tour-next");
  await go("Next, twice", (async () => (fireEvent.click(button, { detail: 1 }), await settle(300), fireEvent.click(at("tour-next"), { detail: 2 })))());
  await go("←", press("ArrowLeft"));
  await go("→", press("ArrowRight"));
  await click("open");
  await go("→", press("ArrowRight"));
  await go("→ held", press("ArrowRight", { repeat: true }));
  for (const held of ["shiftKey", "altKey", "ctrlKey", "metaKey"]) await go(`→ with ${held}`, press("ArrowRight", { [held]: true }));
  // The key is another's: a field, a list, a menu that is open.
  await go("→ in the field", press("ArrowRight", {}, at("field")));
  for (const [what, html] of [["a canvas", '<div class="react-flow"><i tabindex="0"></i></div>'], ["a tab", '<i role="tab" tabindex="0"></i>'], ["a menu open", '<div role="menu"></div>']]) {
    const other = document.createElement("div");
    other.innerHTML = html;
    document.body.append(other);
    await go(`→ with ${what}`, press("ArrowRight", {}, other.querySelector("i") ?? document.body));
    other.remove();
  }
  // Or something on the page took it already.
  const taken = document.createElement("i");
  taken.addEventListener("keydown", (e) => e.preventDefault());
  document.body.append(taken);
  await go("→ taken already", press("ArrowRight", {}, taken));
  taken.remove();
  await go("→", press("ArrowRight"));
  await click("open");
  await settle(300);
  seen.push(["its screen gone", now(), await hint(at("tour-back"))]);
  await go("Previous", click("tour-back"));
  await go("←", press("ArrowLeft"));
  expect(seen).toEqual([
    ["at the start", "one [Next]‹Next (→)›"],
    ["←, on the first", "one [Next]‹Next (→)›"],
    ["→", "two [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["Previous step (←)"],
    ["Previous", "one [Next]‹Next (→)›"],
    ["Next, twice", "two [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["←", "one [Next]‹Next (→)›"],
    ["→", "two [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ held", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with shiftKey", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with altKey", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with ctrlKey", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with metaKey", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ in the field", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with a canvas", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with a tab", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ with a menu open", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→ taken already", "three [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["→", "four [<chevron-left>Previous] [Next]‹Next (→)›"],
    ["its screen gone", "four [off <chevron-left>Previous] [Next]‹Next (→)›", ["This step's screen is gone: it can't be replayed"]],
    ["Previous", "four [off <chevron-left>Previous] [Next]‹Next (→)›"],
    ["←", "four [off <chevron-left>Previous] [Next]‹Next (→)›"],
  ]);
});

it("follows a list of one thing to do, whatever changes in it", async () => {
  const items: Record<string, object[]> = {
    original: [{ label: "a word", done: false }], b: [{ label: "a word", done: true }], c: [{ label: "a word", done: true, note: "a good one" }],
    d: [{ label: "a word", done: true, note: "a good one", badge: "new" }], e: [{ label: "another", done: true, note: "a good one", badge: "new" }], f: [],
  };
  await start(tour([step("open", { done: opened }), step("write", { target: () => ["#field"], confirm: true, checklist: (o) => items[o.value("#field") ?? "f"] as never })]));
  await click("open");
  await settle(300);
  const seen: unknown[] = [];
  for (const word of Object.keys(items)) {
    if (word !== "original") await type("field", word);
    await settle(200);
    seen.push([word, look("tour-checklist")]);
  }
  expect(seen).toEqual([
    ["original", ["<circle> a word"]],
    ["b", ["<check> a word"]],
    ["c", ["<check> a word a good one"]],
    ["d", ["<check> a word new a good one"]],
    ["e", ["<check> another new a good one"]],
    ["f", null],
  ]);
});

it("skips a step that may be, or the rest of the tour with it", async () => {
  const seen: unknown[] = [];
  for (const over of [{}, { skipEndsTour: true }]) {
    await start(tour([step("one", { skippable: true, done: opened, ...over }), step("two", { confirm: true }), step("three", { confirm: true })]));
    seen.push(card().at(-1), (await next(click("tour-skip"))).slice(0, 2), loadToursDone());
    cleanup();
    localStorage.clear();
  }
  expect(seen).toEqual(["[Skip]", ["First pipeline 2/3 [<x> Quit tour]", "Step two"], {  }, "[Skip]", ["<circle-check>", "First pipeline · done‹You built ship.›"], {  }]);
});

it("closes on Escape unless something open takes the key, and says where the tours are", async () => {
  await start(tour([step("one"), step("two")]));
  const seen: unknown[] = [];
  for (const [what, html] of [["a menu", '<div role="menu"></div>'], ["a window", '<div role="dialog"></div>'], ["the terminal", '<div data-testid="tmux-terminal"><input></div>']]) {
    const other = document.createElement("div");
    other.innerHTML = html;
    document.body.append(other);
    await press("Escape", {}, other.querySelector("input") ?? document.body);
    seen.push([what, shown("tour-popover")]);
    other.remove();
  }
  seen.push(await next(press("Escape")), loadToursDone());
  await settle(4000);
  seen.push(card());
  await click("start");
  await settle(300);
  seen.push(await next(click("tour-quit")));
  expect(seen).toEqual([
    ["a menu", true],
    ["a window", true],
    ["the terminal", true],
    ["Tour closed · Settings › General › Tutorials"],
    {  },
    [],
    ["Tour closed · Settings › General › Tutorials"],
  ]);
});

it("tidies up once, whatever way it ends", async () => {
  const tidied: string[] = [];
  const messy = tour([step("one", { confirm: true })], { teardown: [{ id: "t", failureTitle: "Not tidied", run: async () => void tidied.push("tidied") }] });
  const seen: unknown[] = [];
  for (const [what, leave] of [["Escape", () => press("Escape")], ["the cross", () => click("tour-quit")], ["the next tour, then Escape", async () => {
    await click("tour-next");
    await settle(300);
    await click("tour-finish");
    await settle(300);
    await press("Escape");
  }]] as [string, () => Promise<unknown>][]) {
    await start(messy, [tour([step("only", { confirm: true })], { id: "first-run" })]);
    seen.push(tidied.length);
    await leave();
    await settle(300);
    seen.push([what, tidied.splice(0)]);
    cleanup();
  }
  // One that fails late says nothing on the card of the next tour.
  let fail!: () => void;
  await start(tour([step("one", { confirm: true })], { teardown: [{ id: "t", failureTitle: "Not tidied", run: () => new Promise<void>((_, no) => (fail = () => no(new Error("late")))) }] }), [tour([step("only", { confirm: true })], { id: "first-run", title: "First run" })]);
  await click("tour-next");
  await settle(300);
  await click("tour-finish");
  await settle(300);
  await act(async () => fail());
  await click("tour-next");
  await settle(300);
  seen.push(card().filter((l) => /First run|late|tidied/.test(l)));
  expect(seen).toEqual([0, ["Escape", ["tidied"]], 0, ["the cross", ["tidied"]], 0, ["the next tour, then Escape", ["tidied"]], ["First run · done‹You built ship.›"]]);
});

it("stops when what it waits for never comes, and offers a way on", async () => {
  const seen: unknown[] = [];
  const missing = step("two", { target: () => ["#nowhere"], waitingFor: "the panel", failureHint: "It was closed.", targetTimeoutMs: 1000 });
  const other = tour([step("only", { confirm: true })], { id: "first-run", title: "First run", minutes: 2, chainNote: "It needs nothing of this one." });
  await start(tour([step("one", { confirm: true }), missing]));
  await click("tour-next");
  await settle(900);
  seen.push(shown("tour-failed-card"));
  await settle(600);
  seen.push(card(), light());
  await click("tour-failed-back");
  await settle();
  seen.push(card(), shown("tutorials"));
  cleanup();
  // What the tour had prepared is said, and nothing of the next one, which is not why it stopped.
  const ready = { title: "Run one", body: "", footnote: "", prepare: [{ id: "p", pending: "", ready: "", failureTitle: "", run: async () => {} }] };
  for (const teardown of [[], [{ id: "t", failureTitle: "", run: async () => {} }]]) {
    await start(tour([missing], { intro: ready, teardown }), [other]);
    await click("tour-intro-start");
    await settle(1500);
    seen.push(card().slice(2, 5));
    cleanup();
  }
  // The daemon said no, one leg of the full tour among several.
  let refused: string | null = null;
  await start(tour([step("one", { refused: () => refused, refusalTitle: "Not launched", refusalHint: "Free a session." })], { teardown: [{ id: "t", failureTitle: "The example is still there", run: async () => Promise.reject(new Error("no daemon")) }] }), [other]);
  refused = "20 sessions already run";
  await settle(500);
  seen.push(card());
  await click("tour-failed-continue");
  await settle(500);
  seen.push(card());
  await click("tour-next");
  await settle(500);
  seen.push(card());
  expect(seen).toEqual([
    false,
    [
      "<triangle-alert> First pipeline",
      "This step could not be completed",
      "Waiting for the panel, which did not appear. It was closed.",
      "Nothing was created, changed or deleted — a tour only ever watches.",
      "Step 2 of 2 [Close] [Back to tours]",
    ],
    ["blocker-all -,- -x-"],
    [],
    true,
    [
      "Waiting for the panel, which did not appear. It was closed.",
      "The steps changed nothing — a tour only ever watches. What its intro prepared stays yours.",
      "Step 1 of 1 [Close] [Back to tours] [Continue]‹First run›",
    ],
    [
      "Waiting for the panel, which did not appear. It was closed.",
      "The steps changed nothing — a tour only ever watches. What its intro prepared stays yours, except what it set up only to show you, which is removed now.",
      "Step 1 of 1 [Close] [Back to tours] [Continue]‹First run›",
    ],
    [
      "<triangle-alert> First pipeline Full tour",
      "Not launched",
      "20 sessions already run",
      "Free a session.",
      "It needs nothing of this one.",
      "<triangle-alert>The example is still there",
      "no daemon",
      "Step 1 of 1 [Close] [Back to tours] [Continue]‹First run›",
    ],
    ["First run 1/1 [<x> Quit tour]", "Step only", "What only is for.", "[Next]‹Next (→)›"],
    [
      "<circle-check>",
      "First run · done‹You built ship.›",
      "writer‹writer› writes out",
      "Other tours",
      "[<play> Overview Canvas, panels, nodes, edges, Triggers. No agent needed. ~4 min]‹Canvas, panels, nodes, edges, Triggers. No agent needed.› [<play> First pipeline An implementer and a tester in a loop, with a verdict. ~8 min]‹An implementer and a tester in a loop, with a verdict.›",
      "[Finish]",
    ],
  ]);
});

it("goes from one tour to the next, on a page left clear", async () => {
  const seen: unknown[] = [];
  const second = tour([step("only", { confirm: true })], { id: "first-run", title: "First run", minutes: 2, blurb: "Launch one.", outro: { title: "You know enough", primaryLabel: "Start", closing: "Now `yours`." } });
  await click(render(<Page first={tour([step("one", { confirm: true })])} rest={[second]} />).getByTestId("cover"));
  seen.push(shown("window"));
  await click("start");
  await settle(300);
  seen.push(shown("window"));
  await click("tour-next");
  await settle(300);
  seen.push(card(), [...at("tour-chain-progress").children].map((el) => (el as HTMLElement).dataset.done));
  await click("cover");
  await click("tour-finish");
  await settle(300);
  seen.push(shown("window"), card(), loadToursDone());
  await click("tour-next");
  await settle(300);
  seen.push(card());
  // Another one, from the last card.
  await click("tour-end-next-first-pipeline");
  await settle(300);
  seen.push(card().slice(0, 2), Object.keys(loadToursDone()));
  await press("Escape");
  await click("start");
  await settle(300);
  await click("tour-next");
  await settle(300);
  localStorage.clear();
  await click("tour-finish-here");
  await settle(300);
  seen.push(card(), Object.keys(loadToursDone()));
  expect(seen).toEqual([
    true,
    false,
    [
      "‹Full tour · 3 of 3 done›",
      "<circle-check>",
      "First pipeline · done‹You built ship.›",
      "3/3",
      "writer‹writer› writes out",
      "Next: First run · ~2 min‹Launch one.› [Finish here] [Continue]",
    ],
    ["true", "true", "true"],
    false,
    ["First run 1/1 [<x> Quit tour]", "Step only", "What only is for.", "[Next]‹Next (→)›"],
    { "first-pipeline": "2026-12-23T10:00:00.600Z" },
    [
      "<circle-check>",
      "You know enough‹You built ship.›",
      "writer‹writer› writes out",
      "Now yours.",
      "Other tours",
      "[<play> Overview Canvas, panels, nodes, edges, Triggers. No agent needed. ~4 min]‹Canvas, panels, nodes, edges, Triggers. No agent needed.› [<play> First pipeline An implementer and a tester in a loop, with a verdict. ~8 min]‹An implementer and a tester in a loop, with a verdict.›",
      "[Start]",
    ],
    ["First pipeline 1/35 [<x> Quit tour]", "Open the Pipelines tab"],
    ["first-pipeline", "first-run"],
    ["Tour closed · Settings › General › Tutorials"],
    ["first-pipeline"],
  ]);
});

it("keeps a picker open while a step points into it, and folds it for the next one", async () => {
  await start(tour([step("open"), step("pick", { target: () => ["#entry"], soft: true, confirm: true }), step("after", { confirm: true })].map((s, i) => (i === 0 ? { ...s, done: (o: TourObservation) => o.present("#menu") } : s))));
  await click("cover");
  await settle(300);
  const seen = [[at("tour-popover").dataset.step, shown("window"), light()] as unknown[]];
  await click("tour-next");
  await settle(300);
  seen.push([at("tour-popover").dataset.step, shown("window"), light()]);
  expect(seen).toEqual([
    [
      "pick",
      true,
      [
        "blocker-top 0,0 -x74",
        "blocker-bottom 0,176 -x-",
        "blocker-left 0,74 94x102",
        "blocker-right 226,74 -x102",
        "zone 94,74 132x102",
        "hole 104,84 112x32",
      ],
    ],
    ["after", false, ["blocker-top 0,0 -x44", "blocker-bottom 0,76 -x-", "blocker-left 0,44 94x32", "blocker-right 186,44 -x32", "hole 94,44 92x32"]],
  ]);
});

it("follows the Run this browser launched, not the one of somebody else", async () => {
  localStorage.setItem("pdo.tour.identity", "k3x9");
  await start(tour([
    step("name", { copyBlock: firstRunName, confirm: true }),
    step("launch", { done: (o) => o.app.launchedRunId != null && o.app.launchedRunId !== o.baseline.launchedRunId }),
  ], { id: "first-run", title: "First run", recapIntro: (app) => `You ran ${app.myRun?.name}.`, recap: (app) => [{ label: app.myRun?.name ?? "nobody's", text: "yours" }] }));
  const seen: unknown[] = [look("tour-copy-block")];
  await click("tour-next");
  await settle(300);
  seen.push((await next(click("another")))[0], (await next(click("launch"))).slice(0, 3));
  expect(seen).toEqual([
    ["my-first-run-k3x9"],
    "First run 2/2 [<x> Quit tour]",
    ["<circle-check>", "First run · done‹You ran my-first-run-k3x9.›", "my-first-run-k3x9‹my-first-run-k3x9› yours"],
  ]);
});

it("brings what a step points at into view, once, a card through its canvas", async () => {
  const far = document.createElement("div");
  far.innerHTML = '<p id="far"></p><p class="react-flow__node" data-id="n1"></p><p class="react-flow__node" data-id="n2"></p><svg><path id="line"></path></svg><p id="flat"></p>';
  document.body.append(far);
  Object.assign(PLACES, { far: [0, 9000, 200, 20], line: [700, 10, 0, 73], flat: [700, 10, 0, 73] });
  const cards = vi.fn();
  const stop = registerCanvasReveal(cards);
  const scrolled: string[] = [];
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => setTimeout(f));
  Element.prototype.scrollIntoView = function () {
    scrolled.push(this.id);
  };
  const [n1, n2] = [...far.querySelectorAll(".react-flow__node")];
  vi.mocked(Element.prototype.getBoundingClientRect).mockImplementation(function (this: Element) {
    return this === n1 || this === n2 ? ({ ...rect(this), width: 50, height: 50, right: 50, bottom: 50 } as DOMRect) : rect(this);
  });
  const seen: unknown[] = [];
  await start(tour([
    step("aimed again", { target: (o) => (opened(o) ? ["#far"] : ["#open"]), confirm: true }),
    step("cards", { target: () => ['.react-flow__node[data-id="n1"]', '.react-flow__node[data-id="n2"]'], confirm: true }),
    // A line drawn straight down has no width, and is there all the same.
    step("a line", { target: () => ["#line"], confirm: true, targetTimeoutMs: 500 }),
    step("nothing", { target: () => ["#flat"], confirm: true, targetTimeoutMs: 500 }),
  ]));
  seen.push(scrolled.splice(0));
  await click("open");
  await settle(1000);
  seen.push(scrolled.splice(0));
  await click("tour-next");
  await settle(1000);
  seen.push(scrolled.splice(0), cards.mock.calls);
  await click("tour-next");
  await settle(1000);
  seen.push(card()[1]);
  await click("tour-next");
  await settle(1000);
  seen.push(card().slice(1, 3));
  stop();
  far.remove();
  expect(seen).toEqual([[], ["far"], [], [[["n1", "n2"]]], "Step a line", ["This step could not be completed", "Waiting for the nothing, which did not appear."]]);
});

it("prepares what a tour needs before it starts, and says why it could not", async () => {
  const seen: unknown[] = [];
  const work: Record<string, { ok: () => void; no: (reason: string) => void; signal?: AbortSignal }> = {};
  const prepare = (id: string) => ({ id, pending: `Making the ${id}`, ready: `The \`${id}\` is there`, failureTitle: `No ${id}`, run: (signal?: AbortSignal) => new Promise<void>((ok, no) => (work[id] = { ok, no: (reason) => no(new Error(reason)), signal })) });
  await start(tour([step("one", { confirm: true })], { intro: { title: "Run one", body: "A Run on a small repository.", footnote: "Nothing of yours is touched.", prepare: [prepare("repository"), prepare("pipeline")] } }));
  seen.push(card(), light(), Object.keys(work));
  await act(async () => work.pipeline.ok());
  await settle();
  const amber = () => document.querySelector(".tr-name--warn") !== null;
  seen.push(card(), amber());
  await act(async () => work.repository.no("git: not a repository"));
  await settle();
  seen.push(card(), amber());
  await click("tour-intro-retry");
  await settle();
  seen.push(card());
  // Both refuse: the first says why.
  await act(async () => work.pipeline.no("no room"));
  await act(async () => work.repository.no("git: gone"));
  await settle();
  seen.push(card().slice(1, 3));
  await click("tour-intro-retry");
  await settle();
  await act(async () => (work.pipeline.ok(), work.repository.ok()));
  await settle();
  seen.push(card());
  await click("tour-intro-start");
  await settle(300);
  seen.push(card());
  await press("Escape");
  await click("start");
  await settle(300);
  await click("tour-intro-later");
  await settle();
  // What was being prepared is called off.
  seen.push(card(), loadToursDone(), work.pipeline.signal?.aborted);
  // A window left open goes as soon as the card shows.
  await click("cover");
  seen.push(shown("window"));
  await click("start");
  await settle();
  seen.push(shown("window"), shown("tour-intro-card"));
  expect(seen).toEqual([
    [
      "<play> First pipeline ~3 min · 1 steps",
      "Run one‹A Run on a small repository.›",
      "<loader-circle> Making the repository",
      "<loader-circle> Making the pipeline",
      "Training data only‹Nothing of yours is touched.› [Later] [off Start]",
    ],
    ["blocker-all -,- -x-"],
    ["repository", "pipeline"],
    [
      "<play> First pipeline ~3 min · 1 steps",
      "Run one‹A Run on a small repository.›",
      "<loader-circle> Making the repository",
      "<circle-check> The pipeline is there",
      "Training data only‹Nothing of yours is touched.› [Later] [off Start]",
    ],
    false,
    [
      "<triangle-alert> First pipeline could not prepare",
      "No repository",
      "git: not a repository",
      "Training data only‹Nothing of yours is touched.› [Close] [Retry]",
    ],
    true,
    [
      "<play> First pipeline ~3 min · 1 steps",
      "Run one‹A Run on a small repository.›",
      "<loader-circle> Making the repository",
      "<loader-circle> Making the pipeline",
      "Training data only‹Nothing of yours is touched.› [Later] [off Start]",
    ],
    ["No pipeline", "no room"],
    [
      "<play> First pipeline ~3 min · 1 steps",
      "Run one‹A Run on a small repository.›",
      "<circle-check> The repository is there",
      "<circle-check> The pipeline is there",
      "Training data only‹Nothing of yours is touched.› [Later] [Start]",
    ],
    ["First pipeline 1/1 [<x> Quit tour]", "Step one", "What one is for.", "[Next]‹Next (→)›"],
    ["Tour closed · Settings › General › Tutorials"],
    {  },
    true,
    true,
    false,
    true,
  ]);
});

it("lights what a step points at, dims the rest, and keeps the page from being touched there", async () => {
  const seen: unknown[] = [];
  const wide = step("wide", { target: () => ["#panel"], soft: true, confirm: true });
  await start(tour([
    step("panels", { target: () => ["#open"], confirm: true, readOnly: () => ["#panel"], explore: ["#field"], asides: () => [{ target: "#save", text: "Saves it" }, { target: "#nowhere", text: "Not there" }] }),
    wide,
  ]));
  seen.push(["alone", ...light()]);
  await click("open");
  await settle(300);
  seen.push(["with a panel to read", ...light(), look("tour-aside")]);
  // The ring, the dashes and the bubbles let the pointer through to what they point at.
  expect([at("tour-aside").style.left, at("tour-aside").style.top, at("tour-aside").style.width].map((v) => /^\d+px$/.test(v))).toEqual([true, true, true]);
  const letsThrough = (id: string) => at(id).classList.contains("pointer-events-none");
  expect(["projecteur-hole", "projecteur-lit", "tour-aside"].map(letsThrough)).toEqual([true, true, true]);
  // Drawn by the stylesheet on the thing itself, and on it alone.
  const marked = () => [...document.querySelectorAll("[data-tour-lit]")].map((el) => el.id).join(" ");
  seen.push(marked());
  // It is read, not changed.
  await click("save");
  seen.push([await press("x", {}, at("field")), fireEvent.paste(at("field")), await press("Tab", {}, at("field")), look("saved")]);
  // What is typed is kept when the dim is pressed, and the press goes no further.
  at("field").focus();
  const dim = document.querySelector<HTMLElement>("[data-projecteur-blocker]")!;
  seen.push([fireEvent.mouseDown(dim), fireEvent.click(dim), document.activeElement === document.body]);
  // The wheel over the dim scrolls the page under it; over the card it is the card's.
  const under = document.getElementById("panel")!;
  Object.defineProperties(under, { scrollHeight: { value: 900 }, clientHeight: { value: 200 } });
  under.style.overflowY = "auto";
  document.elementsFromPoint = () => [dim, at("field"), under];
  seen.push([fireEvent.wheel(dim, { deltaY: 30 }), under.scrollTop, fireEvent.wheel(at("tour-popover"), { deltaY: 30 }), under.scrollTop]);
  // What moves takes its light along, at once.
  for (const [event, to] of [["scroll", [300, 50, 80, 20]], ["resize", [100, 50, 80, 20]]] as const) {
    PLACES.open = [...to];
    act(() => void window.dispatchEvent(new Event(event)));
    seen.push([event, light().at(-1)]);
  }
  await click("tour-next");
  await settle(300);
  seen.push(["a wide one", ...light(), marked()]);
  expect(letsThrough("projecteur-zone")).toBe(true);
  await click("save");
  seen.push([await press("x", {}, at("field")), look("saved")]);
  expect(seen).toEqual([
    ["alone", "blocker-top 0,0 -x44", "blocker-bottom 0,76 -x-", "blocker-left 0,44 94x32", "blocker-right 186,44 -x32", "hole 94,44 92x32"],
    [
      "with a panel to read",
      "blocker 0,0 94x600",
      "blocker 94,0 92x44",
      "blocker 94,76 92x524",
      "blocker 186,0 214x600",
      "blocker 400,0 300x100",
      "blocker 400,300 300x300",
      "blocker 700,0 300x600",
      "lit 400,100 300x200",
      "hole 94,44 92x32",
      ["Saves it"],
    ],
    "open",
    [false, false, true, ["0"]],
    [false, false, true],
    [false, 30, true, 30],
    ["scroll", "hole 294,44 92x32"],
    ["resize", "hole 94,44 92x32"],
    [
      "a wide one",
      "blocker-top 0,0 -x94 soft",
      "blocker-bottom 0,306 -x- soft",
      "blocker-left 0,94 394x212 soft",
      "blocker-right 706,94 -x212 soft",
      "zone 394,94 312x212",
      "panel",
    ],
    [true, ["1"]],
  ]);
});

it("welcomes who has never run anything, once, and starts the tour picked", async () => {
  vi.mocked(Element.prototype.getBoundingClientRect).mockRestore();
  const seen: unknown[] = [];
  await openShell("", { pipelines: {} });
  await settle(500);
  seen.push(screen.getByRole("dialog", { name: "Welcome to PDO" }) === at("tour-welcome"), look("tour-welcome"));
  await press("Escape");
  await settle();
  seen.push([shown("tour-welcome"), localStorage.getItem("pdo.tour.offered")]);
  await closeShell();
  // Asked, or with a Run on the daemon, it is not shown.
  for (const [what, world, offered] of [["asked already", {}, "1"], ["a daemon that ran", { runs: { r1: { run: runOf({ a: ranOnce("completed") }, { pipeline_name: "ship", pipeline_id: "ship" }), pipeline: ship } } }, null]] as const) {
    if (offered) localStorage.setItem("pdo.tour.offered", offered);
    await openShell("", { pipelines: { ship }, ...world });
    await settle(500);
    seen.push([what, shown("tour-welcome")]);
    await closeShell();
  }
  // Nor before the daemon has said whether there are any.
  const late = held([]);
  await openShell("", { pipelines: { ship }, before: (d) => d.on("GET /runs", () => late.answer()) });
  await settle(500);
  const early = shown("tour-welcome");
  late.release();
  await settle(500);
  expect([early, shown("tour-welcome")]).toEqual([false, true]);
  await closeShell();
  const welcomedAgain: unknown[] = [];
  for (const way of ["tour-welcome-first-pipeline", "tour-welcome-full"]) {
    document.documentElement.dataset.brand = "acogni-driver";
    await openShell("", { pipelines: { ship } });
    await settle(500);
    seen.push(look("tour-welcome")!.slice(0, 2));
    await click(way);
    await settle(500);
    seen.push([way, localStorage.getItem("pdo.tour.offered"), ...card().slice(0, 2)]);
    // Left at once: the page is there, not the welcome again.
    await click(["tour-intro-later", "tour-intro-close", "tour-quit"].find(shown)!);
    await settle(300);
    welcomedAgain.push([shown("tour-intro-card"), shown("tour-welcome")]);
    await closeShell();
    delete document.documentElement.dataset.brand;
  }
  expect(welcomedAgain).toEqual([[false, false], [false, false]]);
  expect(seen).toEqual([
    true,
    [
      "<icon> PDO",
      "<icon> by Acogni",
      "[<play> Full tour 3 tours ~16 min]",
      "Or pick one",
      "[<compass> Overview Canvas, panels, nodes, edges, Triggers. No agent needed. ~4 min]‹Canvas, panels, nodes, edges, Triggers. No agent needed.› [<rocket> First run Fill New Run step by step, launch on a throwaway repository. ~4 min]‹Fill New Run step by step, launch on a throwaway repository.› [<workflow> First pipeline An implementer and a tester in a loop, with a verdict. ~8 min]‹An implementer and a tester in a loop, with a verdict.›",
      "Quit any tour Esc [Later]‹Tours stay in Settings › General › Tutorials›",
    ],
    [false, "1"],
    ["asked already", false],
    ["a daemon that ran", false],
    ["<icon> Driver", "[<play> Full tour 3 tours ~16 min]"],
    ["tour-welcome-first-pipeline", "1", "First pipeline 1/35 [<x> Quit tour]", "Open the Pipelines tab"],
    ["<icon> Driver", "[<play> Full tour 3 tours ~16 min]"],
    [
      "tour-welcome-full",
      "1",
      "<play> Overview ~4 min · 18 steps",
      "Tour of PDO‹A walk around the screen on a real Run: the canvas, the panels, a node and its output, an edge, the Runs, Triggers and Pipelines tabs. The tour prepares everything first; nothing needs an agent.›",
    ],
  ]);
});
