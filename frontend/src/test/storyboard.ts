import { expect, vi } from "vitest";
import { observation, type TourRunDetailInput, type TourRunEntry } from "../hooks/tour/tourObservation";
import {
  beginSteps, canAdvance, canGoBack, confirmStep, copyBlockOf, currentStep, goBack, isStepDone, needsConfirm, observeTour,
  recapOf, skipStep, startTour, stepAsides, stepBody, stepNote, stepReadOnly, stepSoft, targetOnScreen, type TourRun,
} from "../lib/tour";
import { carriedPorts } from "../lib/edgePorts";
import type { TourDef, TourObservation, TourStep } from "../lib/tourDef";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";

/**
 * A guided tour played on a drawn page. The page is written in words, put in the real document and read
 * back by the tour's real eyes; the canvas shows the nodes and edges of the open tab of the real editor.
 *
 * A word is a `data-testid`, or a bit of CSS: `run-row[data-run-row=r1]>run-select`, `#right[data-panel]`.
 * It ends with `=text` for a field that holds this text, with `:text` for a sentence (`_` is a space).
 */
const words = new WeakMap<Element, string>();

export function drawnPage(first: string) {
  document.body.innerHTML = "";
  // jsdom lays nothing out, and no pointer hovers: every drawn element has a box, `[hovered]` stands for `:hover`.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 10, 10));
  const find = Document.prototype.querySelector;
  vi.spyOn(document, "querySelector").mockImplementation((selector: string) => find.call(document, selector.replace(":hover", "[hovered]")));

  const draw = (word: string, inside: Element) => {
    const [, testId, extra, kind, said = ""] = /^([\w-]*)((?:[#.][\w-]+|\[[^\]]+\])*)(?:([=:])(.*))?$/.exec(word)!;
    const el = document.createElement(kind === "=" || extra.includes("[checked]") ? "input" : "div");
    if (testId) el.dataset.testid = testId;
    for (const part of extra.match(/[#.][\w-]+|\[[^\]]+\]/g) ?? []) {
      const [name, value = ""] = part.replace(/^\[|\]$/g, "").split("=");
      if (part[0] === "#") el.id = part.slice(1);
      else if (part[0] === ".") el.classList.add(part.slice(1));
      else el.setAttribute(name, value.replaceAll("_", " "));
    }
    if (el instanceof HTMLInputElement) Object.assign(el, extra.includes("[checked]") ? { type: "checkbox", checked: true } : { value: said.replaceAll("_", " ") });
    else el.textContent = said.replaceAll("_", " ");
    words.set(el, testId + extra);
    inside.append(el);
    return el;
  };
  const place = (className: string, id: string, word: string) => {
    const el = document.createElement("div");
    el.className = className;
    el.dataset.id = id;
    words.set(el, word);
    document.body.append(el);
  };
  const drawn = () => [...document.querySelectorAll("*")].filter((el) => words.has(el));

  const page = {
    /** What the page knows of the Runs: its list, the Run opened in the inspector, the one this browser launched. */
    runs: [] as TourRunEntry[],
    detail: null as TourRunDetailInput | null,
    launched: null as string | null,
    /** Change the page: `+word` appears, `-word` goes (and all that starts with it), `word=text` is typed in a field. */
    change(changes: string) {
      for (const change of changes.split(/\s+/).filter(Boolean)) {
        if (change[0] === "+") change.slice(1).split(">").reduce((inside, word) => drawn().find((el) => el.parentElement === inside && words.get(el) === word) ?? draw(word, inside), document.body as Element);
        else if (change[0] === "-") {
          const gone = drawn().filter((el) => words.get(el)!.split("[")[0] === change.slice(1) || words.get(el) === change.slice(1));
          if (gone.length === 0) throw new Error(`${change}: not on the page`);
          for (const el of gone) el.remove();
        } else {
          const [word, text] = change.split("=");
          const field = drawn().find((el) => words.get(el) === word);
          if (!(field instanceof HTMLInputElement)) throw new Error(`${change}: no such field on the page`);
          field.value = text.replaceAll("_", " ");
        }
      }
    },
    see(baseline: TourObservation["baseline"] | null): TourObservation {
      for (const el of drawn()) if (/^(node|edge) /.test(words.get(el)!)) el.remove();
      const { openTabs, activeTabId } = useEditStore.getState();
      const shown = openTabs.find((tab) => tab.id === activeTabId)?.pipeline;
      for (const node of shown?.nodes ?? []) place("react-flow__node", node.id, `node ${node.name ?? node.id}`);
      const named = (id: string) => shown?.nodes.find((node) => node.id === id)?.name ?? id;
      shown?.edges.forEach((edge, i) => place("react-flow__edge", `e-${i}`, `edge ${named(edge.source.node)}(${carriedPorts(edge.source).join()})→${named(edge.target.node)}`));
      const now = observation(page.runs, page.detail, page.launched, baseline as TourObservation["baseline"]);
      return baseline ? now : { ...now, baseline: now.app };
    },
  };
  page.change(first);
  return page;
}
export type DrawnPage = ReturnType<typeof drawnPage>;

/** Bring a tab to the front of the canvas: of a pipeline, or of the Run `runId`. */
export const showTab = (runId: string | undefined, id: string, pipeline: object) =>
  useEditStore.setState({ openTabs: [{ id, runId, pipeline, prompts: {}, dirty: false } as unknown as OpenPipeline], activeTabId: id });

const sentences = (text: string) => text.split(/(?<=[.!?])\s+/).filter(Boolean);
const lit = (selectors: string[]) => selectors.map((selector) => {
  const el = document.querySelector(selector);
  const around = words.get(el?.parentElement as Element);
  return el ? `${around?.startsWith("[") ? `${around}>` : ""}${words.get(el)}` : "nothing";
}).join(", ") || "nothing";

/** The card and the lit areas, as the reader sees them. */
function frame(tour: TourDef, run: TourRun, o: TourObservation): string {
  if (run.phase === "failed") {
    const { stepId, title, reason, waitingFor, hint } = run.failure!;
    return `stopped on ${stepId}: ${title ? `${title}, ${reason}` : `waited for ${waitingFor}`} | ${sentences(hint ?? "")[0] ?? ""}`;
  }
  if (run.phase === "finished") return `finished: ${recapOf(tour, o.app).map(({ label, text }) => `${label}, ${text}`).join("; ")}`;
  if (run.phase === "intro") return "intro";
  const step = currentStep(tour, run)!;
  const said = [stepBody(step, o), stepNote(step, o) ?? ""].map((text) => sentences(text)[0]).filter(Boolean);
  const list = (step.checklist?.(o) ?? []).map((item) => `[${{ true: "x", false: " " }[`${item.done}`]}] ${item.label}${item.badge ? ` (${item.badge})` : ""}${item.note ? `, ${item.note}` : ""}`);
  const also = [...stepReadOnly(step, o).map((s) => `see ${lit([s])}`), ...stepAsides(step, o).filter((a) => o.present(a.target)).map((a) => `note on ${lit([a.target])}: ${sentences(a.text)[0]}`)];
  const buttons = [
    needsConfirm(tour, run, o) ? (canAdvance(tour, run, o) ? "Next" : "(Next)") : "",
    canGoBack(tour, run, o) ? (targetOnScreen(tour.steps[run.index - 1], o) ? "Previous" : "Previous, off screen") : "",
    step.skippable ? "Skip" : "",
    copyBlockOf(step) ? "Copy" : "",
  ].filter(Boolean);
  return [`${step.id}: ${[...said, ...list].join(" ")}`, `${stepSoft(step, o) ? "around " : ""}${lit(step.target(o))}${also.map((a) => `, ${a}`).join("")}`, buttons.join(" · ")].join(" | ");
}

/** What a card must hold in whatever state: short, readable, with a block to paste where the reader types. */
function wellWritten(step: TourStep, o: TourObservation, never: RegExp, atMost: number) {
  const body = stepBody(step, o);
  expect.soft(step.title, step.id).toMatch(/^[A-Z].{3,62}[^.]$/);
  expect.soft(sentences(body).length, `${step.id}: ${body}`).toBeLessThanOrEqual(atMost);
  expect.soft(`${step.title} ${body} ${stepNote(step, o) ?? ""}`, step.id).not.toMatch(never);
  expect.soft(step.waitingFor, step.id).not.toBe("");
  if (step.confirm === true) expect.soft(copyBlockOf(step), step.id).not.toBeNull();
}

/** Previous, then a long look at the page: the step before stays there, and Next, or its own gesture, leads back. */
function replays(tour: TourDef, run: TourRun, o: TourObservation, now: number) {
  if (!canGoBack(tour, run, o)) return;
  const hold = (from: TourRun, at: number) => Array.from({ length: 30 }, (_, i) => at + i * 1_000).reduce((r, time) => observeTour(tour, r, o, time), from);
  const back = hold(goBack(tour, run, o), now);
  expect([back.phase, back.index], `Previous from ${currentStep(tour, run)!.id}`).toEqual(["running", run.index - 1]);
  if (!needsConfirm(tour, back, o)) return expect(targetOnScreen(currentStep(tour, back)!, o)).toBe(true);
  const again = hold(confirmStep(tour, back, o), now);
  expect([again.phase, again.index], `Next back to ${currentStep(tour, run)!.id}`).toEqual(["running", run.index]);
}

const PRESS = { Start: beginSteps, Next: confirmStep, Previous: goBack, Skip: skipStep };
/**
 * What happens (a button of the card, `20s` of waiting, a change of the page, or a gesture in the app), and the
 * card after it: what it says | what it lights | its buttons. A part that did not change is `=`, a whole card `same`.
 */
export type Shot = [what: string | (() => void), card: unknown];

/**
 * Plays the tour on the page, shot after shot. From its beginning, each new step is also left with Previous and
 * found again. `from` a step, the page is whatever the case needs.
 */
export function play(tour: TourDef, page: DrawnPage, shots: Shot[], { from, never = /^$/, sentences: atMost = 2 }: { from?: string; never?: RegExp; sentences?: number } = {}) {
  let o = page.see(null);
  const { baseline } = o;
  let now = 0;
  let run = startTour(tour, o);
  if (from) {
    const index = tour.steps.findIndex((s) => s.id === from);
    run = { ...run, phase: "running", index, satisfiedOnEntry: isStepDone(tour.steps[index], o) };
  }
  let entered = -1;
  let before: string[] = [];
  /** What each card says after its first sentence. */
  const more: Record<string, string[]> = {};
  const seen = shots.map(([what]): Shot => {
    if (typeof what === "function") what();
    else if (!(what in PRESS) && !/^\d+s$/.test(what) && what !== "") page.change(what);
    o = page.see(baseline);
    if (typeof what === "string" && what in PRESS) run = PRESS[what as keyof typeof PRESS](tour, run, o);
    else for (let left = typeof what === "string" && /^\d+s$/.test(what) ? parseInt(what) * 10 : 1; left > 0; left--) run = observeTour(tour, run, o, (now += 100));
    if (run.phase === "running") {
      const step = currentStep(tour, run)!;
      wellWritten(step, o, never, atMost);
      const rest = [stepBody(step, o), stepNote(step, o) ?? ""].flatMap((text) => sentences(text).slice(1));
      more[step.id] = [...new Set([...(more[step.id] ?? []), ...rest])];
      if (!from && run.index !== entered) replays(tour, run, o, now);
      entered = run.index;
    }
    const parts = frame(tour, run, o).split(" | ");
    const card = parts.map((part, i) => (part && part === before[i] ? "=" : part)).join(" | ");
    const same = parts.join() === before.join();
    before = parts;
    return [what, same ? "same" : card.trimEnd()];
  });
  expect(seen.map(([, card]) => card)).toEqual(shots.map(([, card]) => card));
  return { run, app: o.app, more };
}
