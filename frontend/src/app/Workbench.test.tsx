/**
 * CORE-697: a side pane collapsed to its rail reopens at the width it had, however many
 * times. The rail stands beside the panel group and narrows it, so a share of the group is
 * not a share of the window. The real panel library runs here on the geometry jsdom lacks:
 * the widths follow the shares it writes (`flex-grow`), the rails take theirs of the window.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetPanelCollapse } from "../hooks/usePanelCollapse";
import { useWorkbenchPanels } from "./useWorkbenchPanels";
import Workbench from "./Workbench";

/** The rail's width as the stylesheet draws it. */
const RAIL = Number(
  /\.sh-rail \{[^}]*?\bwidth: (\d+)px/.exec(readFileSync(join(process.cwd(), "src/app/shell.css"), "utf8"))?.[1],
);
const SEPARATORS = 2;
let zoom = 1;

/** An element's width in CSS px, as a browser lays the Workbench out. */
function cssWidth(el: Element): number {
  const group = el.closest("[data-group]");
  if (!group) return 0;
  const rails = document.querySelectorAll(".sh-rail").length;
  const width = window.innerWidth / zoom - rails * RAIL;
  if (el === group) return width;
  if (!el.matches("[data-panel]")) return 0;
  const grow = (panel: Element) => Number.parseFloat((panel as HTMLElement).style.flexGrow || "1");
  const total = [...group.querySelectorAll("[data-panel]")].reduce((sum, panel) => sum + grow(panel), 0);
  return ((width - SEPARATORS) * grow(el)) / total;
}

/** Its left edge in the group: the library orders the panels by it. */
function cssLeft(el: Element): number {
  let left = 0;
  for (let prev = el.previousElementSibling; prev; prev = prev.previousElementSibling) {
    left += prev.matches("[data-panel]") ? cssWidth(prev) : 1;
  }
  return left;
}

const observers = new Set<GeometryObserver>();
class GeometryObserver {
  private targets = new Set<Element>();
  private callback: ResizeObserverCallback;
  constructor(callback: ResizeObserverCallback) {
    this.callback = callback;
    observers.add(this);
  }
  observe(el: Element) {
    this.targets.add(el);
  }
  unobserve(el: Element) {
    this.targets.delete(el);
  }
  disconnect() {
    observers.delete(this);
  }
  notify() {
    const entries = [...this.targets].map((target) => ({
      target,
      borderBoxSize: [{ inlineSize: cssWidth(target), blockSize: 800 }],
    }));
    this.callback(entries as unknown as ResizeObserverEntry[], this as unknown as ResizeObserver);
  }
}

/** The browser's turn after a change: microtasks, then the resize observers. */
async function settle() {
  await act(async () => {
    await Promise.resolve();
  });
  act(() => [...observers].forEach((observer) => observer.notify()));
}

function Page({ routerCollapsed = false }: { routerCollapsed?: boolean }) {
  const panels = useWorkbenchPanels({ routerCollapsed, keysOn: true, runs: [], detailLabel: "alpha" });
  return <Workbench panels={panels} left="Runs" center="Canvas" right="Node" />;
}

async function open(props: { routerCollapsed?: boolean } = {}) {
  const root = document.createElement("div");
  root.id = "root";
  document.body.append(root);
  const page = render(<Page {...props} />, { container: root });
  await settle();
  return page;
}

async function reload() {
  cleanup();
  document.getElementById("root")?.remove();
  await open();
}

const paneWidth = (id: "left" | "right") => cssWidth(document.getElementById(id)!);

async function press(key: "[" | "]") {
  fireEvent.keyDown(window, { key });
  await settle();
}

const RAILS = {
  left: { key: "[", rail: "runs-rail" },
  right: { key: "]", rail: "detail-rail" },
} as const;

async function collapseAndReopen(id: "left" | "right") {
  const { key, rail } = RAILS[id];
  await press(key);
  expect(screen.getByTestId(rail)).toBeInTheDocument();
  expect(paneWidth(id)).toBe(0);
  await press(key);
  expect(screen.queryByTestId(rail)).toBeNull();
}

beforeEach(() => {
  localStorage.clear();
  window.innerWidth = 1600;
  vi.stubGlobal("ResizeObserver", GeometryObserver);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return Math.round(cssWidth(this));
  });
  vi.spyOn(HTMLElement.prototype, "offsetLeft", "get").mockImplementation(function (this: HTMLElement) {
    return this.closest("[data-group]") ? cssLeft(this) : 0;
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return new DOMRect(0, 0, cssWidth(this) * zoom, 800);
  });
});

afterEach(() => {
  cleanup();
  document.getElementById("root")?.remove();
  document.documentElement.style.removeProperty("--app-zoom");
  localStorage.clear();
  act(() => resetPanelCollapse());
  observers.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe.each([1, 1.1, 1.2])("Workbench at a UI scale of %s", (scale) => {
  beforeEach(() => {
    zoom = scale;
    document.documentElement.style.setProperty("--app-zoom", String(scale));
  });

  it.each(["left", "right"] as const)("the %s pane keeps its width over collapses to its rail", async (id) => {
    await open();
    const width = paneWidth(id);
    expect(width).toBeCloseTo(id === "left" ? 260 : 400, -1);
    for (let i = 0; i < 4; i++) {
      await collapseAndReopen(id);
      expect(Math.abs(paneWidth(id) - width)).toBeLessThan(0.5);
    }
    await reload();
    expect(Math.abs(paneWidth(id) - width)).toBeLessThan(0.5);
  });

  it("each pane keeps its width while the other one is on its rail", async () => {
    await open();
    const [left, right] = [paneWidth("left"), paneWidth("right")];
    for (let i = 0; i < 4; i++) {
      await press("[");
      expect(Math.abs(paneWidth("right") - right)).toBeLessThan(0.5);
      await press("]");
      await press("[");
      expect(Math.abs(paneWidth("left") - left)).toBeLessThan(0.5);
      await press("]");
      expect(Math.abs(paneWidth("right") - right)).toBeLessThan(0.5);
    }
  });

  it("a reload with a pane on its rail keeps both widths", async () => {
    await open();
    const [left, right] = [paneWidth("left"), paneWidth("right")];
    await press("[");
    for (let i = 0; i < 4; i++) {
      await reload();
      expect(Math.abs(paneWidth("right") - right)).toBeLessThan(0.5);
    }
    await press("[");
    expect(Math.abs(paneWidth("left") - left)).toBeLessThan(0.5);
  });

  it("a pane on its rail reopens at its width after the window changed", async () => {
    await open();
    const left = paneWidth("left");
    await press("[");
    window.innerWidth = 1900;
    await settle();
    await press("[");
    expect(Math.abs(paneWidth("left") - left)).toBeLessThan(0.5);
  });

  it("the node panel keeps its width when it closes for want of a node, its rail aside", async () => {
    const page = await open();
    const right = paneWidth("right");
    await press("]");
    page.rerender(<Page routerCollapsed />);
    await settle();
    expect(screen.queryByTestId("detail-rail")).toBeNull();
    page.rerender(<Page />);
    await settle();
    await press("]");
    expect(Math.abs(paneWidth("right") - right)).toBeLessThan(0.5);
  });
});
