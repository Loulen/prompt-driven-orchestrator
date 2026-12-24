import { act, createEvent, fireEvent } from "@testing-library/react";
import { settle } from "./steps";

/**
 * jsdom lays nothing out, and the canvas draws no wire before its cards are measured. Here a card
 * has the size its style sheet gives it (`canvas.css`), its handles sit on its border, and what is
 * under the pointer is found from there: the scenarios press, pull and drop as a hand does.
 */
type Box = { x: number; y: number; width: number; height: number };
type Spot = { x: number; y: number };
const rect = ({ x, y, width, height }: Box) => ({ x, y, width, height, left: x, top: y, right: x + width, bottom: y + height, toJSON: () => ({}) }) as DOMRect;
const canvas = { width: 1400, height: 1000 };

function size(node: Element): [number, number] {
  const card = node.querySelector<HTMLElement>(".cv-n, .cv-mk, .cv-note, .cv-region, .cv-region-chrome");
  if (!card) return [0, 0];
  if (card.matches(".cv-region, .cv-region-chrome")) return [parseFloat(card.style.width), parseFloat(card.style.height)];
  if (card.matches(".cv-note")) return [200, 40];
  if (card.matches("[data-decorated]")) return [208, 47];
  if (card.matches(".cv-mk")) return [80, 24];
  const runs = card.querySelector(".cv-n__runs") ? 22 : 0;
  if (card.matches("[data-compact]")) return [168, 30 + runs];
  const outputs = card.querySelectorAll(".cv-n__out").length;
  const cells = card.querySelectorAll(".cv-n__cell").length - outputs;
  return [208, 26 + (outputs + cells ? 7 + 16 * (outputs + Math.ceil(cells / 2)) : 0) + runs + 18 * card.querySelectorAll(".cv-n__budget").length];
}
const numbers = (text: string) => (text.match(/-?[\d.]+(?=px|\))/g) ?? []).map(Number);
export function view(): Spot & { zoom: number } {
  const [x = 0, y = 0, zoom = 1] = numbers(document.querySelector<HTMLElement>(".react-flow__viewport")?.style.transform ?? "");
  return { x, y, zoom };
}
/** Where a point of the drawing is under the pointer. */
const onScreen = ({ x, y }: Spot): Spot => ({ x: view().x + x * view().zoom, y: view().y + y * view().zoom });

/** The box of a card in the drawing, or of one of its handles. */
export function box(el: Element): Box {
  const node = el.closest<HTMLElement>(".react-flow__node")!;
  const [x, y] = numbers(node.style.transform);
  const [width, height] = size(node);
  if (el === node) return { x, y, width, height };
  const { style, dataset } = el as HTMLElement;
  if (el.classList.contains("emergent-body-target")) return { x, y, width, height };
  if (!dataset.handleid?.startsWith("rim-")) {
    const side = dataset.handlepos;
    return { x: x + (side === "left" ? 0 : side === "right" ? width - 1 : width / 2), y: y + (side === "top" ? 0 : side === "bottom" ? height - 1 : height / 2), width: 1, height: 1 };
  }
  // A strip of the rim: its insets are counted inside the card's 1 px border.
  const [left, right, top, bottom, w, h] = [style.left, style.right, style.top, style.bottom, style.width, style.height].map((v) => (v && v !== "auto" ? parseFloat(v) : NaN));
  const wide = Number.isNaN(w) ? width - 2 - left - right : w;
  const high = Number.isNaN(h) ? height - 2 - top - bottom : h;
  return { x: x + (Number.isNaN(left) ? width - 1 - right - wide : 1 + left), y: y + (Number.isNaN(top) ? height - 1 - bottom - high : 1 + top), width: wide, height: high };
}
// A border belongs to its card, whatever the zoom rounded.
const inside = (p: Spot, b: Box, e = 0.01) => p.x >= b.x - e && p.x <= b.x + b.width + e && p.y >= b.y - e && p.y <= b.y + b.height + e;

const watchers = new Set<Watcher>();
class Watcher {
  private readonly heard: ResizeObserverCallback;
  /** What it was told of each element it watches. */
  private readonly told = new Map<Element, string>();
  constructor(heard: ResizeObserverCallback) {
    this.heard = heard;
  }
  observe(target: Element) {
    this.told.set(target, "");
    watchers.add(this);
  }
  unobserve(target: Element) {
    this.told.delete(target);
  }
  disconnect() {
    this.told.clear();
    watchers.delete(this);
  }
  /** Everything that changed since the last frame, in one go as a browser does. */
  look() {
    const entries = [...this.told].filter(([el, was]) => measure(el).join() !== was).map(([target]) => ({ target }) as ResizeObserverEntry);
    for (const { target } of entries) this.told.set(target, measure(target).join());
    if (entries.length > 0) this.heard(entries, this as unknown as ResizeObserver);
  }
}
const frame = (el: Element) => el.matches(".react-flow, .react-flow__renderer, .react-flow__pane") || el.querySelector(":scope > .react-flow") !== null;
const measure = (el: Element): [number, number] => (frame(el) ? [canvas.width, canvas.height] : el.classList.contains("react-flow__node") ? size(el) : [0, 0]);

/** Lays the page out until `undo()`; as in a browser, whoever watches a size hears of it at the next frame. */
export function layOut() {
  Object.assign(canvas, { width: 1400, height: 1000 });
  const undo: (() => void)[] = [];
  const put = (on: object, key: string, what: PropertyDescriptor) => {
    const was = Object.getOwnPropertyDescriptor(on, key);
    Object.defineProperty(on, key, { configurable: true, ...what });
    undo.push(() => (was ? Object.defineProperty(on, key, was) : delete (on as Record<string, unknown>)[key]));
  };
  for (const [key, i] of [["offsetWidth", 0], ["offsetHeight", 1], ["clientWidth", 0], ["clientHeight", 1]] as const) {
    put(HTMLElement.prototype, key, { get(this: HTMLElement) { return measure(this)[i]; } });
  }
  put(HTMLElement.prototype, "getBoundingClientRect", {
    value(this: HTMLElement) {
      if (!this.matches(".react-flow__node, .react-flow__handle")) return rect(frame(this) ? { x: 0, y: 0, ...canvas } : { x: 0, y: 0, width: 0, height: 0 });
      const { width, height, ...at } = box(this);
      return rect({ ...onScreen(at), width: width * view().zoom, height: height * view().zoom });
    },
  });
  put(document, "elementFromPoint", { value: (x: number, y: number) => under({ x: (x - view().x) / view().zoom, y: (y - view().y) / view().zoom }) });
  // Whoever captures the pointer hears it wherever it goes.
  put(HTMLElement.prototype, "setPointerCapture", { value(this: HTMLElement) { capture(this); } });
  put(HTMLElement.prototype, "releasePointerCapture", { value: () => capture(null) });
  put(globalThis, "ResizeObserver", { value: Watcher, writable: true });
  put(globalThis, "DOMMatrixReadOnly", { writable: true, value: class { m22: number; constructor(text: string) { this.m22 = numbers(text)[2] ?? 1; } } });
  // Nothing changes size on a page nobody touched.
  let touched = true;
  const page = new MutationObserver(() => (touched = true));
  page.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  const frames = setInterval(() => {
    if (!touched) return;
    touched = false;
    for (const watcher of [...watchers]) watcher.look();
  }, 16);
  return () => {
    clearInterval(frames);
    page.disconnect();
    watchers.clear();
    for (const back of undo.reverse()) back();
  };
}
/** The canvas gets another size: a pane folds, the window changes. */
export async function resize(width: number, height = canvas.height) {
  Object.assign(canvas, { width, height });
  document.body.dataset.width = String(width);
  await settle(50);
}

const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
export const nodeEl = (id: string) => document.querySelector<HTMLElement>(`.react-flow__node[data-id="${id}"]`)!;
/** Whether a handle takes the pointer: `@xyflow/react/dist/style.css` gives it to those a wire can start from or land on now. */
const takes = (handle: HTMLElement) => handle.style.pointerEvents !== "none" && handle.matches(".connectionindicator, .connectingfrom");
/** The frame left around the cards a box has picked: it is dragged as one. */
function group(): { el: HTMLElement; box: Box } | null {
  const el = document.querySelector<HTMLElement>(".react-flow__nodesselection-rect");
  const [, , , x, y] = numbers(el?.parentElement?.style.transform ?? "");
  return el && { el, box: { x, y, width: parseFloat(el.style.width), height: parseFloat(el.style.height) } };
}
/** What is under a point of the drawing: a rim first, then a card's body, the card, the pane. */
function under(p: Spot): HTMLElement {
  const picked = group();
  if (picked && inside(p, picked.box)) return picked.el;
  const last = (selector: string, taken: (el: HTMLElement) => boolean = () => true) => all(selector).filter((el) => taken(el) && inside(p, box(el))).at(-1);
  const card = last(".react-flow__node", (el) => el.style.pointerEvents !== "none");
  return last("[data-handleid^=rim-]", takes) ?? last(".emergent-body-target", takes) ?? card?.querySelector<HTMLElement>(".cv-n, .cv-mk, .cv-note") ?? card ?? document.querySelector<HTMLElement>(".react-flow__pane")!;
}

let captor: Element | null = null;
const capture = (by: Element | null) => void (captor = by);
const mouse = (type: "Down" | "Move" | "Up", under: Element, p: Spot, init: object) => {
  const on = captor ?? under;
  const { x, y } = onScreen(p);
  for (const kind of [`pointer${type}`, `mouse${type}`] as const) {
    const event = createEvent[kind](on, { clientX: x, clientY: y, button: 0, isPrimary: true, ...init });
    // The drags of the canvas listen on the window an event names; jsdom takes no other than its own.
    Object.defineProperty(event, "view", { value: window });
    fireEvent(on, event);
  }
  if (type === "Up") captor = null;
};
/** Presses at the first point of the drawing, goes through the others and lets go; `on` is what is pressed there. */
export async function pull(points: Spot[], { on = under(points[0]), keys = {}, hold = false }: { on?: Element; keys?: object; hold?: boolean } = {}) {
  mouse("Down", on, points[0], keys);
  await settle();
  // A hand goes through the points in between.
  for (const [i, to] of points.slice(1).entries()) {
    const from = points[i];
    const steps = Math.max(1, Math.ceil(Math.hypot(to.x - from.x, to.y - from.y) / 20));
    for (let s = 1; s <= steps; s++) {
      const p = { x: from.x + ((to.x - from.x) * s) / steps, y: from.y + ((to.y - from.y) * s) / steps };
      await act(async () => mouse("Move", under(p), p, keys));
    }
    await settle();
  }
  const drop = async (at = points.at(-1)!) => (mouse("Up", under(at), at, keys), settle(20));
  if (!hold) await drop();
  return drop;
}
/** Clicks what is under a point of the drawing, or the element `on` there. */
export async function hit(p: Spot, { on = under(p), ...init }: { on?: Element; button?: number } & MouseEventInit = {}) {
  mouse("Down", on, p, init);
  mouse("Up", on, p, init);
  const { x, y } = onScreen(p);
  if (init.button === 2) fireEvent.contextMenu(on, { clientX: x, clientY: y, button: 2 });
  else fireEvent.click(on, { clientX: x, clientY: y, detail: 1, ...init });
  await settle(20);
}
/** Holds a key down over what `during` does: Control picks several cards, Shift draws a box over them. */
export async function holding(key: string, during: () => Promise<unknown>) {
  fireEvent.keyDown(document, { key, code: `${key}Left` });
  await settle();
  await during();
  fireEvent.keyUp(document, { key, code: `${key}Left` });
  await settle(20);
}
/** The middle of a card, on its body. */
export function middle(id: string): Spot {
  const { x, y, width, height } = box(nodeEl(id));
  return { x: x + width / 2, y: y + height / 2 };
}
/** A point of a card's body, from its corner. The middle is as near to a side as to another: a wire is not dropped there. */
export function within(id: string, dx: number, dy: number): Spot {
  const { x, y } = box(nodeEl(id));
  return { x: x + dx, y: y + dy };
}
/** Drags a card by its middle; the first two pixels only say that it is a drag. */
export const dragCard = (id: string, dx: number, dy: number, keys?: object) => {
  const { x, y } = middle(id);
  return pull([{ x, y }, { x: x + 2, y }, { x: x + 2 + dx, y: y + dy }], { keys });
};
/** A point on a side of a card, `offset` px along it, the middle when unsaid. */
export function rim(id: string, side: "left" | "right" | "top" | "bottom", offset?: number): Spot {
  const { x, y, width, height } = box(nodeEl(id));
  const across = side === "left" || side === "right";
  const along = offset ?? (across ? height : width) / 2;
  return across ? { x: side === "left" ? x : x + width, y: y + along } : { x: x + along, y: side === "top" ? y : y + height };
}
