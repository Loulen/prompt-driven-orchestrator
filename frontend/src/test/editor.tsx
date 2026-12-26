import "./yjsClock";
import { act, cleanup, render } from "@testing-library/react";
import { vi } from "vitest";
import { startDraftSessions } from "../pipeline/store/draftSessions";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import type { Selection } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { resetExtensions } from "../shared/extensions/store";
import type { RunState } from "../shared/generated/RunState";
import { resetToasts } from "../shared/ui/toast";
import { useWiringStore } from "../stores/wiringStore";
import { box, layOut } from "./canvasPage";
import EditorHost, { type Bar } from "./EditorHost";
import { pipelineDaemon } from "./pipelineDaemon";
import { changes } from "./pipelineDoc";
import { look, moved, settle } from "./steps";

/** The editor on screen over the daemon's pipelines in memory; it is 10:00 UTC on 23 December 2026. */
export let daemon: ReturnType<typeof pipelineDaemon>;
export const store = () => useEditStore.getState();
export const tab = () => store().openTabs.find((t) => t.id === store().activeTabId)!;
let stop = () => {};

export function startEditor() {
  vi.useFakeTimers({ now: Date.parse("2026-12-23T10:00:00Z") });
  vi.stubEnv("TZ", "UTC");
  localStorage.clear();
  const undo = [layOut(), startDraftSessions(useEditStore)];
  stop = () => undo.forEach((f) => f());
}
export async function stopEditor() {
  cleanup();
  await vi.advanceTimersByTimeAsync(0);
  stop();
  for (const reset of [resetExtensions, resetToasts]) reset();
  for (const each of [useEditStore, useWiringStore, useGestureRightsStore]) each.setState(each.getInitialState() as never, true);
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
}

type Runs = NonNullable<Parameters<typeof pipelineDaemon>[1]>;
/** Opens `id`, the first one of `seed` when unsaid, or the Run `run`, on a page of 1400 × 1000. */
export async function openEditor(seed: Parameters<typeof pipelineDaemon>[0], { id = Object.keys(seed ?? {})[0], runs = {}, run, bar, before }: { id?: string; runs?: Runs; run?: RunState; bar?: Bar; before?: (d: typeof daemon) => void } = {}) {
  daemon = pipelineDaemon(seed, runs);
  before?.(daemon);
  const asks: string[] = [];
  const ui = (now?: RunState) => <EditorHost run={now ?? null} bar={bar} ask={(what) => void asks.push(what)} />;
  const view = render(ui(run));
  await act(() => (run ? store().openRunPipeline(run.run_id) : store().openPipeline(id)));
  await settle(300);
  daemon.sent(/./);
  fresh.clear();
  seeded = new Set(store().openTabs.flatMap((t) => idsOf(t.pipeline)));
  read.clear();
  for (const t of store().openTabs) read.set(t.id, t.pipeline);
  texts = tab().prompts;
  return {
    /** What the page asked of the rest of the app since the last call. */
    asks: () => asks.splice(0),
    /** The Run moves. */
    run: async (now: RunState) => (view.rerender(ui(now)), settle(50)),
  };
}

/** What a scenario can write: an id drawn at random, by its order of arrival: the first new one of a scenario is `new1`. */
const fresh = new Map<string, string>();
let seeded = new Set<string>();
const idsOf = (p: EditorPipelineDef) => [...p.nodes, ...(p.notes ?? []), ...(p.loops ?? [])].map((e) => e.id);
export function named(text: string): string {
  for (const t of store().openTabs) for (const id of idsOf(t.pipeline)) if (!seeded.has(id) && !fresh.has(id)) fresh.set(id, `new${fresh.size + 1}`);
  // Half a pixel is what a hand can do: the rest of the decimals come from the zoom.
  const round = text.replace(/\d+\.\d{6,}/g, (n) => String(Math.round(Number(n) * 10) / 10));
  return [...fresh].reduce((line, [id, name]) => line.replaceAll(id, name), round);
}
/** The lines the last gestures changed in the pipeline in front, since the last call. */
export function changed(): string[] {
  const { id, pipeline } = tab();
  const lines = changes(read.get(id) ?? pipeline, pipeline).map(named);
  read.set(id, pipeline);
  return lines;
}
const read = new Map<string, EditorPipelineDef>();
export const picked = () => {
  const { kind, id, edgeIndex, regionId, noteId, ...more } = store().selection as Selection & Record<string, unknown>;
  return named([kind, id ?? edgeIndex ?? regionId ?? noteId, ...Object.values(more)].filter((v) => v != null).join(" "));
};

/** Selects a node, a note or a loop, or the wire at a place of the list; what the pane showed before is forgotten. */
export async function select(what: string | number) {
  const { nodes, notes = [] } = tab().pipeline;
  const one = typeof what === "number" ? { kind: "edge", id: null, edgeIndex: what } : nodes.some((n) => n.id === what) ? { kind: "node", id: what } : notes.some((n) => n.id === what) ? { kind: "note", id: null, noteId: what } : { kind: "region", id: null, regionId: what };
  await act(async () => store().setSelection(one as Selection));
  await settle(100);
  shows = pane();
}
/** The pane on the right, with what a screen reader says of it. */
export const pane = () => look("pane", { roles: true });
let shows: string[] | null = null;
/** What the last gestures changed: in the pipeline, in the prompts, then in the pane. */
export function effect() {
  const prompts = tab().prompts;
  const typed = Object.entries(prompts).filter(([id, text]) => text !== texts[id]).map(([id, text]) => `prompt of ${id}: ${text}`);
  texts = prompts;
  const now = pane();
  const lines = moved(shows, now);
  shows = now;
  return [...changed(), ...typed, ...(lines.length ? ["in the pane", ...lines] : [])];
}
let texts: Record<string, string> = {};

const marks = (el: HTMLElement) => Object.entries(el.dataset).filter(([k, v]) => v !== undefined && !/^(testid|kind|regionId|noteId|id)$/.test(k)).map(([k, v]) => (v === "true" || v === "" ? k : `${k}=${v}`)).join(" ");
const said = (el: Element) => (look(el) ?? []).join(" / ");
const place = (el: HTMLElement) => {
  const [, x, y] = el.style.transform.match(/translate\((-?[\d.]+)px, (-?[\d.]+)px\)$/) ?? [];
  return `@${Math.round(Number(x))},${Math.round(Number(y))}`;
};
/** The ▶ on the top right corner of a card. It is drawn in the canvas: inside the card, no wire would leave it its click. */
export function playOf(el: HTMLElement): HTMLElement | undefined {
  const { x, y, width } = box(el);
  return [...document.querySelectorAll<HTMLElement>(".cv-n__playat")].find((at) => !at.closest(".react-flow__node") && place(at) === `@${Math.round(x + width)},${Math.round(y)}`);
}
const highest = (selector: string) => Math.max(0, ...[...document.querySelectorAll<HTMLElement>(selector)].map((el) => Number(el.style.zIndex)));
/** Each card with its box, its marks and what it says, then its ▶. */
export function cards(only = /./): string[] {
  const wires = highest(".react-flow__edges svg, .react-flow__edgelabel-renderer *");
  return [...document.querySelectorAll<HTMLElement>(".react-flow__node")].filter((el) => only.test(el.dataset.id!)).map((el) => {
    const { x, y, width, height } = box(el);
    const card = el.querySelector<HTMLElement>(".cv-n, .cv-mk, .cv-note, .cv-region, .cv-region-chrome")!;
    const play = playOf(el);
    const inCard = el.querySelector(".cv-n__play") && " / its ▶ is in the card";
    const onIt = play && ` / ${said(play)}${Number(play.style.zIndex) > wires ? "" : " under the wires"}`;
    return named([`${el.dataset.id} @${Math.round(x)},${Math.round(y)} ${width}x${height}`, marks(card), card.querySelector("[data-warn]") && "warn", `| ${said(el)}${inCard ?? ""}${onIt ?? ""}`].filter(Boolean).join(" "));
  });
}
/** Each wire: the points it goes through, how it is drawn, then its labels and where they are. */
export function wires(only = /./): string[] {
  const edges = [...document.querySelectorAll<SVGElement>(".react-flow__edge")].filter((el) => only.test(el.dataset.id!));
  return edges.flatMap((el) => {
    const id = el.dataset.id!;
    const line = el.querySelector<SVGPathElement>(".cv-edge__line")!;
    const points = el.querySelector(`[data-testid="orthogonal-edge-hit-${id}"]`)!.getAttribute("d")!.replace(/[ML]\s*/g, "").replace(/\s*,\s*/g, ",");
    const colour = (line.style.stroke || "not drawn").replace(/var\(--(color-)?([\w-]+)\)/, "$2").replace("cv-edge", "");
    const under = el.closest("svg")!.style.zIndex === "0" ? "under the cards" : "";
    const labels = [...document.querySelectorAll<HTMLElement>(`[data-testid^="edge-"][data-testid*="-${id}"]`)].filter((l) => !(l instanceof SVGElement) && !l.closest("button") && !/seg-handle/.test(l.dataset.testid!) && !(l.tagName === "BUTTON"));
    const handles = document.querySelectorAll(`[data-testid^="edge-seg-handle-${id}-"]`).length;
    return [
      [`${id} ${el.getAttribute("aria-label")?.replace("Edge from ", "").replace(" to ", ">")} ${points}`, colour, line.style.strokeDasharray && "dashed", under, handles && `${handles} handles`].filter(Boolean).join(" "),
      ...labels.map((l) => [`  ${l.dataset.testid!.match(/^edge-(\w+)-/)![1]} ${place(l)}`, marks(l), l.style.zIndex === "0" && "under the cards", said(l)].filter(Boolean).join(" ")),
    ];
  });
}
/** What the page announces in its corner. */
export const toasts = () => look(document.querySelector(".d-toasts")!)!;
