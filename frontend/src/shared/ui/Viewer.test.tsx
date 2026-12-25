// The viewer of images and diagrams, and the diagram zoomed in its page. jsdom cannot run mermaid
// (it measures nothing): `mermaid` itself is replaced, the code that calls it is the real one.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { resetAppearance, updateAppearance } from "../../hooks/useAppearance";
import { pressAgrandir } from "../../test/agrandir";
import { settle } from "../../test/daemon";
import { fakeObservers } from "../../test/observers";
import { seen } from "../../test/seen";
import { table } from "../../test/table";
import { foreground } from "../lib/foreground";
import { installAgrandirShortcut } from "../lib/agrandirShortcut";
import { blockHeight, HINT_MS, MAX_BLOCK_HEIGHT, svgNaturalSize } from "./mermaidBlock";
import Viewer from "./Viewer";
import { imageVisuals, type Visual } from "./visual";
import ZoomableMermaid from "./ZoomableMermaid";

/** What mermaid draws of a source: an SVG, `null` when it cannot read it, a promise while it works. */
const drawn = vi.hoisted(() => ({ of: null as unknown as (source: string) => unknown, set: [] as { themeVariables: Record<string, string>; securityLevel: string }[] }));
vi.mock("mermaid", () => ({
  default: {
    initialize: (options: (typeof drawn.set)[number]) => drawn.set.push(options),
    parse: async (source: string) => (await drawn.of(source)) !== null,
    render: async (_id: string, source: string) => ({ svg: await drawn.of(source) }),
  },
}));

const svg = (viewBox: string, inside = "<g/>") => `<svg width="100%" viewBox="${viewBox}">${inside}</svg>`;
/** The stage is as many screen pixels; jsdom lays nothing out. */
function stage(width: number, height: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(height);
}
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
  drawn.of = () => svg("0 0 600 400");
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const id = (name: string) => screen.getByTestId(`viewer-${name}`);
const off = (name: string) => (id(name) as HTMLButtonElement).disabled;
const key = (name: string) => fireEvent.keyDown(window, { key: name });
/** The visual as it lies on the stage: `x, y at zoom`, or `hidden` while its size is unknown. */
const lies = () => {
  const { transform, visibility } = id("content").style;
  const [x, y, k] = transform.match(/-?[\d.]+/g)!.map((n) => Math.round(Number(n) * 1000) / 1000);
  return `${visibility === "hidden" ? "hidden " : ""}${x}, ${y} at ${k}`;
};
/** The image tells its size, as the browser does once it is loaded. */
function loaded(width: number, height: number) {
  const img = id("image");
  Object.defineProperty(img, "naturalWidth", { configurable: true, value: width });
  Object.defineProperty(img, "naturalHeight", { configurable: true, value: height });
  fireEvent.load(img);
}
const open = (visuals: Visual[] = imageVisuals(["/a.png"]), index = 0, onClose: () => void = () => {}) => render(<Viewer visuals={visuals} index={index} onClose={onClose} />);

it("closes on Escape, its cross, the shortcut or a click beside the visual, on nothing else, and hands the focus back", () => {
  const closed = vi.fn();
  const page = vi.fn();
  const modal = vi.fn();
  window.addEventListener("keydown", page);
  const offModal = foreground.register({ kind: "target", layer: "modal", toggle: modal });
  const uninstall = installAgrandirShortcut();
  const at = (x: number) => ({ clientX: x, clientY: 10 });
  const click = (down: Element, up: Element, moved = 0) => {
    fireEvent.pointerDown(down, at(10));
    fireEvent.pointerUp(up, at(10 + moved));
    fireEvent.click(up === down ? up : id("stage"), at(10 + moved));
  };
  const gestures: [string, () => unknown, number][] = [
    ["Escape", () => key("Escape"), 1],
    ["its cross", () => fireEvent.click(id("close")), 1],
    ["the shortcut that expands", () => expect(pressAgrandir()).toBe(true), 1],
    ["a click beside the visual", () => click(id("stage"), id("stage")), 1],
    ["a trembling one", () => click(id("stage"), id("stage"), 3), 1],
    ["a drag that ends beside", () => click(id("stage"), id("stage"), 30), 0],
    ["a click on the visual", () => click(id("image"), id("image")), 0],
    ["a press on the visual, released beside", () => click(id("image"), id("stage")), 0],
    ["another key", () => key("a"), 0],
    ["the arrows", () => (key("ArrowRight"), key("ArrowLeft")), 0],
  ];
  render(<button type="button">Opener</button>);
  const opener = screen.getByRole("button", { name: "Opener" });
  const got = gestures.map(([name, gesture]) => {
    act(() => opener.focus());
    closed.mockClear();
    const { unmount } = open(imageVisuals(["/a.png", "/b.png"]), 0, closed);
    expect(document.activeElement).toBe(screen.getByRole("dialog"));
    gesture();
    unmount();
    expect(document.activeElement).toBe(opener);
    return [name, closed.mock.calls.length];
  });
  expect(got).toEqual(gestures.map(([name, , times]) => [name, times]));
  // The keys it took reached nobody else, nor did the shortcut reach the window under it.
  expect([page.mock.calls.map(([e]) => (e as KeyboardEvent).key), modal.mock.calls.length]).toEqual([["a"], 0]);
  // Gone, it listens to nothing.
  closed.mockClear();
  key("Escape");
  expect([closed.mock.calls.length, page.mock.calls.length]).toEqual([0, 2]);
  window.removeEventListener("keydown", page);
  uninstall();
  offModal();
});

it("walks a series of images and diagrams without going round, each one fitted anew", async () => {
  stage(1000, 800);
  const series: Visual[] = [
    { kind: "image", src: "/a.png", alt: "The plan" },
    { kind: "mermaid", source: "graph TD; A-->B" },
    ...imageVisuals(["/c.png", "/c.png"]),
  ];
  const { rerender } = open(series, 0);
  const where = () => {
    const image = screen.queryByTestId("viewer-image")?.getAttribute("src");
    return [id("counter").textContent, image ?? "diagram", ["prev", "next"].filter(off).join(), lies()];
  };
  const steps: [string, () => unknown, unknown[]][] = [
    ["opened", () => {}, ["1 of 4", "/a.png", "prev", "hidden 0, 0 at 1"]],
    ["its size is known", () => loaded(2000, 1000), ["1 of 4", "/a.png", "prev", "48, 174 at 0.452"]],
    ["before the first", () => key("ArrowLeft"), ["1 of 4", "/a.png", "prev", "48, 174 at 0.452"]],
    ["zoomed, then the next, a diagram", () => (fireEvent.click(id("zoom-in")), key("ArrowRight")), ["2 of 4", "diagram", "", "175, 175 at 1"]],
    ["the next, by its button", () => fireEvent.click(id("next")), ["3 of 4", "/c.png", "", "hidden 0, 0 at 1"]],
    ["a small one is not enlarged", () => loaded(200, 100), ["3 of 4", "/c.png", "", "400, 350 at 1"]],
    ["the same image again is another visual", () => key("ArrowRight"), ["4 of 4", "/c.png", "next", "hidden 0, 0 at 1"]],
    ["after the last", () => key("ArrowRight"), ["4 of 4", "/c.png", "next", "hidden 0, 0 at 1"]],
    ["one that cannot be loaded still shows", () => fireEvent.error(id("image")), ["4 of 4", "/c.png", "next", "468, 368 at 1"]],
    ["back, by its button", () => fireEvent.click(id("prev")), ["3 of 4", "/c.png", "", "hidden 0, 0 at 1"]],
    ["the page opens another one", () => rerender(<Viewer visuals={series} index={1} onClose={() => {}} />), ["2 of 4", "diagram", "", "175, 175 at 1"]],
    ["back, by the key", () => key("ArrowLeft"), ["1 of 4", "/a.png", "prev", "hidden 0, 0 at 1"]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    await settle(50);
    got.push([name, where()]);
  }
  expect(got).toEqual(steps.map(([name, , at]) => [name, at]));
  expect(screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Close", "Previous visual", "Next visual", "Zoom out", "Zoom in", "Fit"]);
  cleanup();

  // Alone, a visual has nothing to walk; its zoom stays.
  open([series[0]]);
  key("ArrowRight");
  expect([id("image").getAttribute("src"), screen.getByRole("dialog").getAttribute("aria-label"), screen.getByRole("dialog").getAttribute("aria-modal")]).toEqual(["/a.png", "The plan", "true"]);
  expect(seen(id("bar"))).toEqual(["[off <zoom-out> Zoom out] 100% [<zoom-in> Zoom in] [off <maximize> Fit]"]);
  expect(["prev", "next", "counter"].map((name) => screen.queryByTestId(`viewer-${name}`))).toEqual([null, null, null]);
  cleanup();

  // Two are a series already.
  open(series.slice(0, 2));
  expect(["prev", "next", "counter"].map((name) => id(name).textContent)).toEqual(["", "", "1 of 2"]);
});

it("zooms by its buttons or the wheel, from the fitted view to 8 times it, moves under a drag, and keeps the page still", async () => {
  stage(1000, 800);
  const closed = vi.fn();
  open(imageVisuals(["/a.png"]), 0, closed);
  loaded(2000, 1000);
  const zoom = () => Number(id("content").dataset.zoom);
  const fitted = zoom();
  const ends = () => ["zoom-out", "zoom-in", "fit"].filter(off).join();
  const times = (n: number, name: string) => Array.from({ length: n }, () => fireEvent.click(id(name)));
  const steps: [string, () => unknown, number, string][] = [
    ["fitted", () => {}, 1, "zoom-out,fit"],
    ["one step in", () => times(1, "zoom-in"), 1.2, ""],
    ["one step out", () => times(1, "zoom-out"), 1, "zoom-out,fit"],
    ["as far as it goes", () => times(20, "zoom-in"), 8, "zoom-in"],
    ["fit", () => times(1, "fit"), 1, "zoom-out,fit"],
  ];
  const got = steps.map(([name, gesture]) => {
    gesture();
    expect(id("percent").textContent).toBe(`${Math.round(zoom() * 100)}%`);
    return [name, Math.round((zoom() / fitted) * 1000) / 1000, ends()];
  });
  expect(got).toEqual(steps.map(([name, , k, disabled]) => [name, k, disabled]));
  expect(lies()).toBe("48, 174 at 0.452");

  // `false`: the browser is told not to zoom or scroll the page.
  const wheel = (name: string, more: object) => fireEvent.wheel(id(name), { deltaY: -100, ...more });
  const zooms = [zoom()];
  const kept = [wheel("stage", {}), zooms.push(zoom()), wheel("stage", { ctrlKey: true, deltaY: -10 }), zooms.push(zoom()), wheel("bar", { ctrlKey: true }), wheel("bar", {})].filter((v) => typeof v === "boolean");
  expect([kept, zooms[1] > zooms[0], zooms[2] > zooms[1]]).toEqual([[false, false, false, true], true, true]);

  fireEvent.click(id("fit"));
  const mouse = (type: string, target: Element | Window, clientX: number, clientY: number) => {
    const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, button: 0 });
    // The drag is followed on `event.view`, which jsdom does not take at creation.
    Object.defineProperty(e, "view", { value: window });
    fireEvent(target, e);
  };
  mouse("mousedown", id("stage"), 10, 10);
  mouse("mousemove", window, 60, 30);
  expect(id("stage")).toHaveClass("cursor-grabbing");
  mouse("mouseup", window, 60, 30);
  // The click that ends a drag is ignored, for an instant.
  await settle();
  expect([lies(), ends(), closed.mock.calls.length]).toEqual(["98, 194 at 0.452", "zoom-out", 0]);
});

it("follows the window's size: a fitted visual stays fitted, a zoomed one stays as it is until it would be too small", async () => {
  const { resized } = fakeObservers();
  stage(1000, 800);
  open();
  loaded(2000, 1000);
  const to = (width: number, height: number) => (stage(width, height), resized(id("stage")));
  const steps: [string, () => unknown][] = [
    ["fitted", () => {}],
    ["a smaller window", () => to(500, 400)],
    ["a larger one", () => to(1000, 800)],
    ["zoomed", () => fireEvent.click(id("zoom-in"))],
    ["a smaller window", () => to(500, 400)],
    ["a much larger one", () => to(3000, 2400)],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    gesture();
    await settle();
    got.push([name, lies(), off("fit") ? "fitted" : "zoomed"]);
  }
  expect(got).toEqual([
    ["fitted", "48, 174 at 0.452", "fitted"],
    ["a smaller window", "48, 99 at 0.202", "fitted"],
    ["a larger one", "48, 174 at 0.452", "fitted"],
    ["zoomed", "-42.4, 128.8 at 0.542", "zoomed"],
    ["a smaller window", "-42.4, 128.8 at 0.542", "zoomed"],
    ["a much larger one", "500, 700 at 1", "fitted"],
  ]);
  vi.unstubAllGlobals();
});

it("keeps the focus when the button that had it is switched off, or when the browser dropped it", () => {
  open();
  loaded(100, 100);
  const viewer = screen.getByRole("dialog");
  fireEvent.click(id("zoom-in"));
  id("fit").focus();
  fireEvent.click(id("fit"));
  expect([off("fit"), document.activeElement]).toEqual([true, viewer]);
  fireEvent.click(id("zoom-in"));
  (document.activeElement as HTMLElement).blur();
  expect(document.activeElement).toBe(document.body);
  fireEvent.click(id("zoom-out"));
  expect([off("zoom-out"), document.activeElement]).toEqual([true, viewer]);
});

it("a diagram is drawn from its source on a card, at its own size, shrunk to the stage, or shown as text when mermaid cannot read it", async () => {
  const cases: [string, unknown, [number, number], string[], string][] = [
    // 600 x 400, and 25 px of card on each side.
    ["it fits", svg("0 0 600 400"), [1200, 900], ["600px", "400px"], "275, 225 at 1"],
    ["larger than the stage", svg("0 0 600 400"), [421, 900], ["600px", "400px"], "48, 337.5 at 0.5"],
    ["without a size of its own", "<svg><g/></svg>", [1200, 900], ["", ""], "440, 390 at 1"],
    ["unreadable", null, [1200, 900], [], "440, 390 at 1"],
    ["at work", new Promise(() => {}), [1200, 900], [], "hidden 0, 0 at 1"],
  ];
  const got = [];
  for (const [name, answer, [width, height]] of cases) {
    vi.restoreAllMocks();
    stage(width, height);
    drawn.of = (source) => (source === "graph TD; A-->B" ? answer : "another source");
    const { unmount } = open([{ kind: "mermaid", source: "graph TD; A-->B" }]);
    await settle(50);
    const box = screen.queryByTestId("viewer-mermaid-svg");
    if (box) expect(box.querySelector("svg g")).not.toBeNull();
    expect(screen.getByTestId("viewer-mermaid")).toHaveClass("border", "bg-surface-1");
    expect([name, screen.queryByTestId("mermaid-error")?.textContent ?? null]).toEqual([name, answer === null ? "graph TD; A-->B" : null]);
    got.push([name, box ? [box.style.width, box.style.height] : [], lies()]);
    unmount();
  }
  expect(got).toEqual(cases.map(([name, , , size, at]) => [name, size, at]));
});

it("a diagram wears the colours of the page, is drawn again when they change, and never runs what its source says", async () => {
  const root = document.documentElement;
  const tokens = ["surface-0", "surface-1", "surface-2", "line", "line-strong", "text", "text-2", "text-3", "primary"];
  const wear = (shade: number) => tokens.forEach((name, i) => root.style.setProperty(`--${name}`, `rgb(${shade}, ${i}, 0)`));
  root.style.setProperty("--fs-sm", "13px");
  stage(1200, 900);
  let n = 0;
  drawn.of = () => svg(`0 0 ${(n += 1)}00 100`);
  wear(1);
  open([{ kind: "mermaid", source: "graph TD; A-->B" }]);
  await settle(50);
  const width = () => screen.getByTestId("viewer-mermaid-svg").style.width;
  const first = width();
  wear(2);
  act(() => updateAppearance((look) => ({ ...look, mode: "light" })));
  await settle(50);
  const second = width();
  const { themeVariables, securityLevel } = drawn.set.at(-1)!;
  wear(1);
  act(() => updateAppearance((look) => ({ ...look, mode: "dark" })));
  await settle(50);
  expect([first === second, second === width(), securityLevel]).toEqual([false, false, "strict"]);
  const named = (vars: Record<string, string>) => Object.fromEntries(Object.entries(vars).map(([key, value]) => [key, value.replace(/^#0(\d)0(\d)00$/, (_, shade, i) => `${shade} ${tokens[Number(i)]}`)]));
  expect(named(themeVariables)).toEqual({
    background: "2 surface-1",
    primaryColor: "2 surface-2",
    primaryBorderColor: "2 line-strong",
    primaryTextColor: "2 text",
    secondaryColor: "2 surface-2",
    secondaryBorderColor: "2 line-strong",
    secondaryTextColor: "2 text-2",
    tertiaryColor: "2 surface-0",
    tertiaryBorderColor: "2 line",
    tertiaryTextColor: "2 text-2",
    lineColor: "2 text-3",
    textColor: "2 text-2",
    mainBkg: "2 surface-2",
    nodeBorder: "2 line-strong",
    nodeTextColor: "2 text",
    edgeLabelBackground: "2 surface-1",
    noteBkgColor: "2 surface-2",
    noteBorderColor: "2 line-strong",
    noteTextColor: "2 text",
    clusterBkg: "2 surface-0",
    clusterBorder: "2 line",
    activeTaskBkgColor: "2 primary",
    titleColor: "2 text",
    fontSize: "13px",
  });
  expect(named(drawn.set.at(-1)!.themeVariables).background).toBe("1 surface-1");
  root.style.cssText = "";
  resetAppearance();
  // A drawing that breaks is shown as its text too.
  cleanup();
  drawn.of = (source) => (source === "A" ? Promise.reject(new Error("no box")) : null);
  open([{ kind: "mermaid", source: "A" }]);
  await settle(50);
  expect(screen.getByTestId("mermaid-error").textContent).toBe("A");
});

const diagram = () => screen.getByTestId("mermaid-diagram");
const tool = (name: string) => screen.getByRole("button", { name });
const greyed = () => screen.getAllByRole("button").filter((b) => b.getAttribute("aria-disabled") === "true").map((b) => b.getAttribute("aria-label")).join();

it("a diagram in a page: fitted in a frame of a limited height, zoomed by its bar up to 4 times", async () => {
  stage(600, MAX_BLOCK_HEIGHT);
  drawn.of = () => svg("-8 -8 800 1200");
  const { container, rerender } = render(<ZoomableMermaid source="graph TD; A-->B" />);
  expect([container.querySelector(".mermaid-block")!.getAttribute("aria-busy"), screen.queryByRole("toolbar")]).toEqual(["true", null]);
  await settle(50);
  expect([diagram().style.width, diagram().style.height, screen.getByTestId("mermaid-zoom-stage").style.height]).toEqual(["800px", "1200px", "420px"]);
  expect(seen(screen.getByRole("toolbar", { name: "Diagram zoom" }))).toEqual(["[off <maximize> Fit] [<zoom-in> Zoom in] [off <zoom-out> Zoom out]"]);
  // Greyed, never `disabled`: the keyboard reaches every button.
  expect(screen.getAllByRole("button").filter((b) => (b as HTMLButtonElement).disabled)).toEqual([]);
  const zoom = () => Math.round((Number(diagram().dataset.zoom) / (396 / 1200)) * 100) / 100;
  const steps: [string, string[], number, string][] = [
    ["fitted: the whole height, less its margins", [], 1, "Fit,Zoom out"],
    ["in", ["Zoom in"], 1.2, ""],
    ["out", ["Zoom out"], 1, "Fit,Zoom out"],
    ["as far as it goes", Array(12).fill("Zoom in"), 4, "Zoom in"],
    ["the whole of it again", ["Fit"], 1, "Fit,Zoom out"],
  ];
  const got = steps.map(([name, clicks]) => (clicks.forEach((c) => fireEvent.click(tool(c))), [name, zoom(), greyed()]));
  expect(got).toEqual(steps.map(([name, , k, off]) => [name, k, off]));
  // Drawn again from another source, it stays in its frame.
  const frame = screen.getByTestId("mermaid-zoom");
  drawn.of = () => svg("-8 -8 800 1200", '<g class="dark"/>');
  rerender(<ZoomableMermaid source="graph TD; A-->C" />);
  await settle(50);
  expect([screen.getByTestId("mermaid-zoom") === frame, diagram().innerHTML.includes('class="dark"')]).toEqual([true, true]);

  table<string, unknown>(
    { "its viewBox": [svg("-8 -8 800 1200"), { width: 800, height: 1200 }], "with commas": ['<svg viewBox="0,0,120,40"></svg>', { width: 120, height: 40 }], none: ["<svg></svg>", null], empty: ['<svg viewBox="0 0 0 10"></svg>', null] },
    svgNaturalSize,
  );
  // [the diagram, the width of the page] → the height of its frame, 12 px of margin on each side.
  table<[number, number, number], number>({ "a small one is not enlarged": [[200, 100, 600], 124], "a wide one shrinks to the page": [[1200, 400, 1200], 416], "a tall one is cut": [[800, 1200, 600], 420] }, ([width, height, page]) =>
    blockHeight({ width, height }, page, MAX_BLOCK_HEIGHT),
  );
});

it("the wheel over a diagram scrolls the page and says how to zoom, for a moment; with Ctrl it zooms the diagram alone", async () => {
  stage(600, MAX_BLOCK_HEIGHT);
  const { unmount } = render(<ZoomableMermaid source="graph TD; A-->B" />);
  await settle(50);
  const zoom = () => Number(diagram().dataset.zoom);
  const hint = () => screen.getByTestId("mermaid-zoom-hint").textContent;
  const fitted = zoom();
  const how = "Pinch or Ctrl + scroll to zoom";
  // [whether the browser scrolls, whether the diagram grew, the hint]
  const wheel = (el: Element, ctrlKey: boolean) => {
    const before = zoom();
    return [fireEvent.wheel(el, { deltaY: -100, ctrlKey }), zoom() > before, hint()];
  };
  expect(wheel(diagram(), false)).toEqual([true, false, how]);
  await settle(HINT_MS - 100);
  expect(wheel(diagram(), false)).toEqual([true, false, how]);
  await settle(HINT_MS - 100);
  expect(hint()).toBe(how);
  await settle(100);
  expect(hint()).toBe("");
  wheel(diagram(), false);
  expect(wheel(screen.getByRole("toolbar"), true)).toEqual([false, false, ""]);
  expect(wheel(screen.getByTestId("mermaid-zoom-stage"), true)).toEqual([false, true, ""]);
  expect(zoom()).toBeGreaterThan(fitted);
  // The end of a wheel gesture comes on a timer: gone by then, the diagram asks nothing of the page.
  unmount();
  vi.stubGlobal("window", undefined);
  try {
    expect(() => vi.advanceTimersByTime(1000)).not.toThrow();
  } finally {
    vi.unstubAllGlobals();
  }
});

it("a diagram joins its document's series while it can be shown, and only then offers the viewer", async () => {
  const log: string[] = [];
  const series = { register: () => (log.push("joined"), () => void log.push("left")), open: () => void log.push("opened") };
  const expand = () => screen.queryByRole("button", { name: "Expand" });
  let answer!: (svg: string | null) => void;
  const asks = () => (drawn.of = () => new Promise((resolve) => (answer = resolve)));
  asks();
  const { unmount } = render(<ZoomableMermaid source="a" series={series} />);
  await settle(50);
  expect([log, expand()]).toEqual([["joined"], null]);
  drawn.of = () => svg("0 0 600 400");
  answer(svg("0 0 600 400"));
  await settle(50);
  expect(seen(screen.getByRole("toolbar"))[0]).toMatch(/\[<expand> Expand\]$/);
  fireEvent.click(expand()!);
  unmount();
  expect(log).toEqual(["joined", "opened", "left"]);

  // It joined, then cannot be drawn.
  log.length = 0;
  asks();
  render(<ZoomableMermaid source="not ::: mermaid" series={series} />);
  await settle(50);
  answer(null);
  await settle(50);
  expect([log, expand(), screen.queryByTestId("mermaid-zoom"), screen.getByTestId("mermaid-error").textContent]).toEqual([["joined", "left"], null, null, "not ::: mermaid"]);
  cleanup();

  // Outside of a series; and one with no size, drawn as it is.
  drawn.of = () => svg("0 0 600 400");
  render(<ZoomableMermaid source="a" />);
  await settle(50);
  expect([tool("Fit") !== null, expand()]).toEqual([true, null]);
  cleanup();
  drawn.of = () => "<svg><g/></svg>";
  render(<ZoomableMermaid source="b" series={series} />);
  await settle(50);
  expect([diagram().innerHTML, screen.queryByRole("toolbar")]).toEqual(["<svg><g></g></svg>", null]);
});
