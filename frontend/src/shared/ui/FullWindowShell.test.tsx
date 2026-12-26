// The full-window screens (Settings, Stats, a Run's Review): their header, their sections, their
// side panel, and whose Escape it is.
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { pressAgrandir } from "../../test/agrandir";
import { fakeObservers } from "../../test/observers";
import { seen } from "../../test/seen";
import { foreground } from "../lib/foreground";
import { installAgrandirShortcut } from "../lib/agrandirShortcut";
import FullWindowShell from "./FullWindowShell";

type Props = Partial<React.ComponentProps<typeof FullWindowShell>>;
const log: string[] = [];
beforeEach(() => void (log.length = 0));
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

/** A surface with a side panel its button opens, and Escape closes first. */
function Surface(props: Props) {
  const [section, setSection] = useState("a");
  const [panel, setPanel] = useState(false);
  const closePanel = () => (log.push("panel closed"), setPanel(false));
  return (
    <FullWindowShell
      title="Surface"
      subtitle={section === "a" ? "Alpha" : "Beta"}
      testId="surface"
      rail={[
        { id: "a", label: "Alpha", icon: <i>@</i> },
        { id: "b", label: "Beta", dirty: true },
        { id: "c", label: "Gamma", dirty: true, dirtyLabel: "2 unsent comments" },
      ]}
      activeRail={section}
      onRailChange={setSection}
      railAriaLabel="Sections"
      railTestIdPrefix="tab"
      headerActions={
        <button type="button" onClick={() => setPanel(true)}>
          Open
        </button>
      }
      onEscape={() => (panel ? closePanel() : log.push("escaped"))}
      onClose={() => log.push("closed")}
      closeLabel="Close surface"
      drawer={
        panel
          ? {
              title: "Panel",
              escHint: "Esc returns to Surface",
              widthClassName: "w-[420px]",
              testId: "surface-panel",
              dataAttributes: { "data-drawer": "x" },
              actions: <button type="button">Act</button>,
              onClose: closePanel,
              content: <p>Panel body</p>,
            }
          : null
      }
      footer={<p>Footer</p>}
      {...props}
    >
      <button type="button">Main</button>
    </FullWindowShell>
  );
}
const button = (name: string) => screen.getByRole("button", { name });
const escape = (el: Element | Window = window) => fireEvent.keyDown(el, { key: "Escape" });

it("lays its header, its sections on the left or in a strip on top, and its page under the app's top bar", () => {
  const scrolled: string[] = [];
  const own = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (this: HTMLElement) {
    scrolled.push(this.dataset.testid!);
  };
  try {
    /** What it shows, then the chosen section, the focus and the title after each key. */
    const look = (props: Props, keys: string[]) => {
      const { container, unmount } = render(<Surface {...props} />);
      const shows = seen(container, { titles: true });
      const rail = screen.getByRole("tablist", { name: "Sections" });
      const after = keys.map((key) => {
        if (key === "click") fireEvent.click(screen.getByTestId("tab-b"));
        else fireEvent.keyDown(rail, { key });
        const chosen = within(rail).getAllByRole("tab").filter((t) => t.getAttribute("aria-selected") === "true" && t.tabIndex === 0);
        return `${key}: ${chosen.map((t) => t.dataset.testid)}, on ${document.activeElement?.getAttribute("data-testid")}, ${screen.getByTestId("surface-header").querySelector("h2")!.textContent}`;
      });
      unmount();
      return [...shows, ...after];
    };
    expect(look({}, ["ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowRight", "x", "click"])).toEqual([
      "SurfaceAlpha",
      "[Open]",
      "[<x> Close surface]",
      "[on Alpha] [Beta ‹Unsaved changes›] [Gamma ‹2 unsent comments›]",
      "[Main]",
      "Footer",
      "ArrowDown: tab-b, on tab-b, SurfaceBeta",
      "ArrowDown: tab-c, on tab-c, SurfaceBeta",
      "ArrowDown: tab-a, on tab-a, SurfaceAlpha",
      "ArrowUp: tab-c, on tab-c, SurfaceBeta",
      "ArrowRight: tab-c, on tab-c, SurfaceBeta",
      "x: tab-c, on tab-c, SurfaceBeta",
      "click: tab-b, on tab-c, SurfaceBeta",
    ]);
    expect(scrolled).toEqual([]);
    expect(look({ railPlacement: "top", railAside: <span>dates</span> }, ["ArrowRight", "ArrowRight", "ArrowRight", "ArrowLeft", "ArrowDown", "x", "click"])).toEqual([
      "SurfaceAlpha",
      "[Open]",
      "[<x> Close surface]",
      "[on @ Alpha‹Alpha›] [Beta‹Beta› ‹Unsaved changes›] [Gamma‹Gamma› ‹2 unsent comments›]",
      "dates",
      "[Main]",
      "Footer",
      "ArrowRight: tab-b, on tab-b, SurfaceBeta",
      "ArrowRight: tab-c, on tab-c, SurfaceBeta",
      "ArrowRight: tab-a, on tab-a, SurfaceAlpha",
      "ArrowLeft: tab-c, on tab-c, SurfaceBeta",
      "ArrowDown: tab-c, on tab-c, SurfaceBeta",
      "x: tab-c, on tab-c, SurfaceBeta",
      "click: tab-b, on tab-c, SurfaceBeta",
    ]);
    // Only the strip scrolls, and brings the chosen tab into view.
    expect([...new Set(scrolled)]).toEqual(["tab-a", "tab-b", "tab-c"]);
  } finally {
    // jsdom has none: its absence is put back, not an `undefined` of its own.
    if (own) Element.prototype.scrollIntoView = own;
    else delete (Element.prototype as Partial<Element>).scrollIntoView;
  }
  // It starts at the bottom edge of the top bar and of the banners under it, which stay in reach.
  render(<Surface />);
  expect(screen.getByTestId("surface-layer").className).toContain("top-[calc(var(--h-topbar)+var(--h-appbanner,0px))]");
  expect(screen.getByTestId("surface").className).toContain("_-_var(--h-topbar)_-_var(--h-appbanner,0px)");
});

it("a strip of tabs too long for its place fades on the side where some are hidden", () => {
  const strip = { shown: 300, all: 300, at: 0 };
  const sizes = { clientWidth: () => strip.shown, scrollWidth: () => strip.all, scrollLeft: () => strip.at };
  const own = Object.entries(sizes).map(([name, get]) => {
    const before = Object.getOwnPropertyDescriptor(Element.prototype, name)!;
    Object.defineProperty(Element.prototype, name, { configurable: true, get });
    return () => Object.defineProperty(Element.prototype, name, before);
  });
  const { resized } = fakeObservers();
  try {
    const { rerender } = render(<Surface railPlacement="top" />);
    const rail = screen.getByRole("tablist", { name: "Sections" });
    let mask = "";
    Object.defineProperty(rail.style, "maskImage", { set: (value: string) => (mask = value) }); // jsdom drops a mask with a `calc`
    const fades = () => (/linear-gradient\(to right, (\w+), .*, (\w+)\)/.exec(mask) ?? ["", "none"]).slice(1).map((c) => (c === "transparent" ? "fades" : c)).join(" ");
    const scroll = (at: number) => ((strip.at = at), fireEvent.scroll(rail));
    const steps: [string, () => unknown, string][] = [
      ["all in place", () => {}, "none"],
      ["the window is narrowed", () => ((strip.all = 500), (strip.shown = 200), resized(rail)), "black fades"],
      ["scrolled a little", () => scroll(40), "fades fades"],
      ["to the end", () => scroll(300), "fades black"],
      ["back to the start", () => scroll(0), "black fades"],
      ["wide enough again", () => ((strip.shown = 500), resized(rail)), "none"],
      ["one tab more", () => ((strip.all = 600), rerender(<Surface railPlacement="top" rail={[{ id: "a", label: "Alpha" }, { id: "d", label: "Delta" }]} />)), "black fades"],
    ];
    // A long name is cut in its tab, and whole on hover.
    expect(within(rail).getByTitle("Alpha")).toHaveClass("max-w-48", "truncate");
    const got = steps.map(([name, gesture]) => (gesture(), [name, fades()]));
    expect(got).toEqual(steps.map(([name, , fade]) => [name, fade]));
  } finally {
    own.forEach((back) => back());
    vi.unstubAllGlobals();
  }
});

it("its side panel closes by its own cross, gives the focus back to what opened it, unless the user is elsewhere", () => {
  render(<Surface />);
  expect(screen.queryByRole("complementary")).toBeNull();
  const open = () => {
    button("Open").focus();
    fireEvent.click(button("Open"));
  };
  open();
  const panel = screen.getByRole("complementary", { name: "Panel" });
  expect(seen(panel)).toEqual(["Panel", "[Act] Esc returns to Surface", "[<x> Close panel]", "Panel body"]);
  expect([panel.dataset.testid, panel.dataset.drawer, panel.classList.contains("w-[420px]"), panel.classList.contains("top-(--h-topbar)")]).toEqual(["surface-panel", "x", true, true]);
  fireEvent.click(button("Main"));
  const steps: [string, () => unknown, string][] = [
    ["its cross, from inside", () => (screen.getByTestId("surface-panel-close").focus(), fireEvent.click(button("Close panel"))), "Open"],
    ["Escape, the focus nowhere", () => ((document.activeElement as HTMLElement).blur(), escape()), "Open"],
    ["Escape, the user in the page", () => (button("Main").focus(), escape()), "Main"],
  ];
  const got = steps.map(([name, close]) => {
    if (!screen.queryByRole("complementary")) open();
    close();
    return [name, screen.queryByRole("complementary"), document.activeElement?.textContent];
  });
  expect(got).toEqual(steps.map(([name, , at]) => [name, null, at]));
  // The surface itself was never closed.
  expect(log).toEqual(["panel closed", "panel closed", "panel closed"]);
});

it("takes an Escape nobody took, so that the same key does not cancel what it opens; without a say on Escape, it closes", () => {
  const { rerender } = render(<Surface />);
  // `false`: the browser is told the key is taken.
  expect(escape()).toBe(false);
  const taken = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
  taken.preventDefault();
  window.dispatchEvent(taken);
  expect(fireEvent.keyDown(window, { key: "a" })).toBe(true);
  rerender(<Surface onEscape={undefined} />);
  escape();
  fireEvent.click(button("Close surface"));
  expect(log).toEqual(["escaped", "closed", "closed"]);

  // A screen over the page: the shortcut that expands does nothing to what is under it.
  const under = vi.fn();
  const off = foreground.register({ kind: "target", layer: "terminal", toggle: under });
  const uninstall = installAgrandirShortcut();
  expect([pressAgrandir(), under.mock.calls.length]).toEqual([false, 0]);
  cleanup();
  expect([pressAgrandir(), under.mock.calls.length]).toEqual([true, 1]);
  uninstall();
  off();
});
