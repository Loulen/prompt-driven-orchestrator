import { act, cleanup, fireEvent, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeObservers, scrollPane } from "../test/observers";
import { table } from "../test/table";
import { pickSection } from "./scrollSpyPick";
import { revealScroll, useActiveTabInView } from "./useActiveTabInView";
import { useFollowBottom } from "./useFollowBottom";
import { useOverflowing } from "./useOverflowing";
import { isAtBottom, usePinToBottom, usePinToEnd } from "./usePinToBottom";
import { useScrollSpy } from "./useScrollSpy";

/** As React keeps them: the same box at each render. */
const boxes = new Map<Element | null, { current: never }>();
const ref = (el: Element | null) => boxes.get(el) ?? boxes.set(el, { current: el as never }).get(el)!;

let observers: ReturnType<typeof fakeObservers>;
beforeEach(() => {
  vi.useFakeTimers();
  observers = fakeObservers();
});
afterEach(() => {
  cleanup();
  expect(observers.left()).toBe(0); // nobody keeps watching a page that is gone
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  boxes.clear();
});

it("a live thread follows its last line, lets go of a reader who scrolls up, and takes them back at the bottom", () => {
  const { el, size } = scrollPane({ height: 1000, shown: 200, at: 800 });
  const content = document.createElement("div");
  const told: number[] = [];
  const onResize = () => told.push(el.scrollTop);
  const { result } = renderHook(() => useFollowBottom(ref(el), ref(content), onResize));
  const hook = result.current;
  /** The content gets this tall; `measured` once the browser says so. */
  const grows = (to: number, measured = true) => () => {
    size.height = to;
    if (measured) observers.resized(content);
  };
  const reads = (at: number) => () => {
    el.scrollTop = at;
    hook.handleScroll();
  };
  const steps: [string, () => void, string][] = [
    ["a line comes", grows(1400), "1200 follows"],
    ["the pane shrinks, a phone's keyboard opens", () => ((size.shown = 100), observers.resized(el)), "1300 follows"],
    ["its own scroll is heard after yet another line came", () => (hook.follow(), grows(1800, false)(), hook.handleScroll()), "1300 follows"],
    ["that line is measured", () => observers.resized(content), "1700 follows"],
    ["the browser snapped it a fraction lower, and more came", () => (grows(2200, false)(), reads(1699.4)()), "1699.4 follows"],
    ["the reader scrolls up", reads(1500), "1500 reads"],
    ["then a little down", reads(1600), "1600 reads"],
    ["a line comes while they read", grows(2400), "1600 reads"],
    ["they scroll back to the last line", reads(2296), "2296 follows"],
    ["a line comes", grows(2500), "2400 follows"],
    ["they scroll up, and press « back to the bottom »", () => (reads(1000)(), hook.follow()), "2400 follows"],
    ["the page puts them somewhere", () => (hook.scrollTo(500), hook.handleScroll()), "500 follows"],
    ["they scroll up from there", reads(498), "498 reads"],
    ["they come back to the last line by themselves, and go up again", () => (reads(2400)(), reads(2000)()), "2000 reads"],
  ];
  const got = steps.map(([what, gesture]) => (act(() => void gesture()), [what, `${el.scrollTop} ${hook.followingRef.current ? "follows" : "reads"}`]));
  expect(got).toEqual(steps.map(([what, , state]) => [what, state]));
  // The caller hears of each resize once the thread is in place.
  expect(told).toEqual([1200, 1300, 1700, 1600, 2400]);
});

it("shows a line of the thread: at the top when what follows fills the pane, else the bottom stays", () => {
  const { el } = scrollPane({ height: 1000, shown: 200, at: 300 });
  const line = document.createElement("article");
  const { result } = renderHook(() => useFollowBottom(ref(el), ref(null)));
  const reveal = (at: number, zoom = 1) => {
    Object.defineProperty(el, "currentCSSZoom", { configurable: true, value: zoom });
    el.getBoundingClientRect = () => new DOMRect(0, 40 * zoom, 0, 0);
    line.getBoundingClientRect = () => new DOMRect(0, (40 + at - el.scrollTop) * zoom, 0, 0);
    const offset = result.current.offsetOf(line);
    act(() => result.current.reveal(line));
    return [offset, el.scrollTop, result.current.followingRef.current];
  };
  table(
    {
      "the last lines": [[950], [950, 800, true]],
      "further up": [[600], [600, 592, false]],
      "the app zoomed in": [[600, 1.25], [600, 592, false]],
      "the first line": [[3], [3, 0, false]],
    } as Record<string, [[number, number?], unknown]>,
    (at) => reveal(...at),
  );

  const nothing = renderHook(() => useFollowBottom(ref(null), ref(null))).result.current;
  act(() => (nothing.follow(), nothing.reveal(line), nothing.scrollTo(3), nothing.handleScroll()));
  expect([nothing.offsetOf(line), nothing.followingRef.current]).toEqual([0, true]);
});

it("a log stays pinned to its end, the bottom or the top, until it is scrolled away, and again for another node or lap", () => {
  const play = (edge: "top" | "bottom") => {
    const { el, size } = scrollPane({ height: 1000, shown: 200, at: edge === "top" ? 0 : 800 });
    const { result, rerender } = renderHook(({ node, iter }) => {
      const end = usePinToEnd(ref(el), node, iter, edge);
      const bottom = usePinToBottom(ref(el), node, iter);
      return edge === "top" ? end : { pinned: bottom.pinnedToBottom, pinnedRef: bottom.pinnedRef, handleScroll: bottom.handleScroll, scrollToEnd: bottom.scrollToBottom };
    }, { initialProps: { node: "a", iter: 1 } });
    const scroll = (at: number) => ((el.scrollTop = at), result.current.handleScroll());
    const from = (d: number) => (edge === "top" ? d : size.height - size.shown - d);
    const steps: [string, () => void][] = [
      ["opened", () => {}], ["7 px away", () => scroll(from(7))], ["8 px away", () => scroll(from(8))], ["back to its end", () => result.current.scrollToEnd()],
      ["scrolled away", () => scroll(from(300))], ["another node", () => rerender({ node: "b", iter: 1 })],
      ["scrolled away again", () => scroll(from(300))], ["another lap", () => rerender({ node: "b", iter: 2 })],
      ["still far from its end when the pane changes size", () => observers.resized(el)],
      ["everything fits", () => ((size.shown = 1000), observers.resized(el))],
    ];
    return steps.map(([what, gesture]) => {
      act(() => void gesture());
      expect(result.current.pinnedRef.current).toBe(result.current.pinned);
      return [what, el.scrollTop, result.current.pinned];
    });
  };
  expect({ bottom: play("bottom"), top: play("top") }).toEqual({
    bottom: [
      ["opened", 800, true],
      ["7 px away", 793, true],
      ["8 px away", 792, false],
      ["back to its end", 800, true],
      ["scrolled away", 500, false],
      ["another node", 500, true],
      ["scrolled away again", 500, false],
      ["another lap", 500, true],
      ["still far from its end when the pane changes size", 500, false],
      ["everything fits", 0, true],
    ],
    top: [
      ["opened", 0, true],
      ["7 px away", 7, true],
      ["8 px away", 8, false],
      ["back to its end", 0, true],
      ["scrolled away", 300, false],
      ["another node", 300, true],
      ["scrolled away again", 300, false],
      ["another lap", 300, true],
      ["still far from its end when the pane changes size", 300, false],
      ["everything fits", 0, true],
    ],
  });
  expect(isAtBottom({ scrollHeight: 100, scrollTop: 0, clientHeight: 200 })).toBe(true);
  const nothing = renderHook(() => usePinToEnd(ref(null), "a", 1, "bottom")).result;
  act(() => (nothing.current.handleScroll(), nothing.current.scrollToEnd()));
  expect(nothing.current.pinned).toBe(true);
});

it("the index lights the section under the reader's eyes, the last one at the end of the page", () => {
  const at = (text: string) => text.split(" ").map((s) => ({ id: s.split(":")[0], top: Number(s.split(":")[1].split("..")[0]), bottom: Number(s.split("..")[1]) }));
  table(
    {
      "the title nearest the top": [["a:-300..-20 b:-20..400 c:400..900", false], "b"],
      "a title in the first fifth wins over the one gone by further": [["a:-300..90 b:100..400", false], "b"],
      "a title lower than that does not": [["a:-300..110 b:101..400", false], "a"],
      "nothing above: the first below": [["a:200..400 b:400..900", false], "a"],
      "at the end, the one that fills the view": [["a:-300..20 b:20..450 c:450..500", true], "b"],
      "at the end, a long last one whose title is gone": [["a:-900..-400 b:-400..500", true], "b"],
      "at the end, equal: the last": [["a:0..250 b:250..500", true], "b"],
    } as const,
    ([sections, end]) => pickSection(at(sections), { top: 0, height: 500 }, end),
  );
  expect([pickSection([], { top: 0, height: 500 }, false), pickSection([], { top: 0, height: 500 }, true)]).toEqual([null, null]);
});

/** A page of three sections, 400, 400 and 150 px tall, in a pane 300 px high. */
function longPage() {
  const { el, size } = scrollPane({ height: 950, shown: 300 });
  el.getBoundingClientRect = () => new DOMRect(0, 50, 100, 300);
  const content = document.createElement("div");
  el.append(content);
  [["one", 0, 400], ["two", 400, 400], ["three", 800, 150]].forEach(([id, top, height]) => {
    const section = document.createElement("section");
    section.dataset.sectionId = `${id}`;
    section.getBoundingClientRect = () => new DOMRect(0, 50 + Number(top) - el.scrollTop, 100, Number(height));
    section.scrollIntoView = (options) => into.push([id, options]);
    content.append(section);
  });
  const into: unknown[] = [];
  return { el, size, content, into };
}

it("the index follows the scroll, holds a section jumped to, and gives the hand back to the reader's own gesture", () => {
  const { el, content, into } = longPage();
  const { result, rerender } = renderHook(({ on }) => useScrollSpy(["one", "two", "three"], ref(el), on), { initialProps: { on: true } });
  const scroll = (to: number) => () => ((el.scrollTop = to), fireEvent.scroll(el));
  const wait = (ms: number) => () => vi.advanceTimersByTime(ms);
  const jump = (id: "one" | "two" | "three") => () => result.current.scrollTo(id);
  const key = (name: string) => () => fireEvent.keyDown(document.body, { key: name });
  const steps: [string, () => void, string][] = [
    ["opened", () => {}, "one"],
    ["scrolled", scroll(380), "two"],
    ["to the end", scroll(650), "three"],
    ["back up", scroll(0), "one"],
    ["« three » is pressed", jump("three"), "three"],
    ["the page glides", scroll(200), "three"],
    ["it stops", wait(150), "three"],
    ["the page moves by itself", scroll(380), "three"],
    ["a letter is typed", () => (key("a")(), scroll(0)()), "three"],
    ["Page down", () => (key("PageDown")(), scroll(380)()), "two"],
    ["« one » is pressed, the browser says when it stopped", () => (jump("one")(), scroll(0)(), fireEvent(el, new Event("scrollend")), scroll(650)()), "one"],
    ["the wheel", () => (fireEvent.wheel(el), scroll(380)()), "two"],
    ["« three » is pressed, already there: nothing scrolls", () => (jump("three")(), wait(600)(), scroll(380)()), "three"],
    ["a finger", () => (fireEvent.touchStart(el), scroll(0)()), "one"],
    ["pressed twice, the second counts", () => (jump("three")(), wait(500)(), jump("two")(), wait(500)()), "two"],
    ["the scroll bar", () => (wait(200)(), fireEvent.pointerDown(el), scroll(0)()), "one"],
    ["a section folds: the page changes size", () => ((el.scrollTop = 380), observers.resized(content)), "two"],
    ["a section crosses the top", () => ((el.scrollTop = 0), observers.crossed(content.children[1])), "one"],
    ["a scroll that ends without a jump", () => ((el.scrollTop = 380), fireEvent(el, new Event("scrollend"))), "one"],
    ["switched off", () => rerender({ on: false }), "one"],
    ["scrolled then", scroll(380), "one"],
  ];
  const got = steps.map(([what, gesture]) => (act(() => void gesture()), [what, result.current.active]));
  expect(got).toEqual(steps.map(([what, , id]) => [what, id]));
  expect(into).toEqual([
    ["three", { behavior: "smooth", block: "start" }],
    ["one", { behavior: "smooth", block: "start" }],
    ["three", { behavior: "smooth", block: "start" }],
    ["three", { behavior: "smooth", block: "start" }],
    ["two", { behavior: "smooth", block: "start" }],
  ]);
  expect(vi.getTimerCount()).toBe(0);

  // A short page, all of it in view: its first section, though its end is there too.
  const short = longPage();
  Object.assign(short.size, { height: 300 });
  short.content.replaceChildren(...[...short.content.children].slice(0, 2));
  [...short.content.children].forEach((section, i) => (section.getBoundingClientRect = () => new DOMRect(0, 50 + 100 * i, 100, 100)));
  expect(renderHook(() => useScrollSpy(["one", "two"], ref(short.el), true)).result.current.active).toBe("one");

  // The app zoomed in: the browser counts the page a few pixels longer than it can scroll, the last section is there all the same.
  const zoomed = longPage();
  zoomed.size.height = 956;
  const big = renderHook(() => useScrollSpy(["one", "two", "three"], ref(zoomed.el), true)).result;
  const zoomedIn = [600, 650].map((to) => (act(() => void ((zoomed.el.scrollTop = to), fireEvent.scroll(zoomed.el))), big.current.active));
  expect(zoomedIn).toEqual(["two", "three"]);

  // Without a page to look at, the first one; and a section that is not on the page is left out.
  expect(renderHook(() => useScrollSpy(["x", "y"], ref(null), true)).result.current.active).toBe("x");
  const other = renderHook(() => useScrollSpy(["gone", "two"], ref(el), true));
  expect(other.result.current.active).toBe("two");
  act(() => other.result.current.scrollTo("gone"));
  other.unmount();
  expect(vi.getTimerCount()).toBe(0); // the jump it was on goes with it
});

it("the active tab is brought into view when it changes, gliding, and at once when the strip changes width", () => {
  table(
    {
      "it shows": [[0, 300, 100, 80], 0], "it starts before": [[200, 300, 100, 80], 100], "it ends past the view": [[0, 300, 260, 80], 40],
      "just in": [[0, 300, 220, 80], 0], "wider than the strip: its start": [[0, 300, 260, 400], 260],
    } as Record<string, [[number, number, number, number], number]>,
    (box) => revealScroll(...box),
  );
  const strip = document.createElement("div");
  strip.innerHTML = "<b></b><b data-active></b>";
  const moves: unknown[] = [];
  let [left, zoom] = [500, 1];
  Object.defineProperties(strip, { clientWidth: { get: () => 300 }, scrollLeft: { get: () => 100 }, currentCSSZoom: { get: () => zoom } });
  strip.getBoundingClientRect = () => new DOMRect(20 * zoom, 0, 300 * zoom, 30);
  strip.querySelector("[data-active]")!.getBoundingClientRect = () => new DOMRect((20 + left - 100) * zoom, 0, 80 * zoom, 30);
  strip.scrollTo = ((to: unknown) => moves.push(to)) as never;
  const { rerender } = renderHook(({ active }) => useActiveTabInView(ref(strip), active), { initialProps: { active: "a" as string | null } });
  rerender({ active: "a" }); // nothing changed
  zoom = 1.25;
  rerender({ active: "b" });
  observers.resized(strip);
  left = 150;
  rerender({ active: "c" }); // it shows
  left = 60;
  rerender({ active: null });
  strip.querySelector("[data-active]")!.removeAttribute("data-active");
  rerender({ active: "d" });
  expect(moves).toEqual([{ left: 280, behavior: "smooth" }, { left: 280, behavior: "smooth" }, { left: 280, behavior: "auto" }]);
  renderHook(() => useActiveTabInView(ref(null), "a"));
});

it("a browser that does not say when a thing changes size, or crosses the view, still follows the reader's scroll", () => {
  vi.unstubAllGlobals(); // jsdom has none of the two
  const { el } = longPage();
  const { result } = renderHook(() => useScrollSpy(["one", "two", "three"], ref(el), true));
  const seen = [result.current.active];
  for (const to of [380, 650]) {
    act(() => void ((el.scrollTop = to), fireEvent.scroll(el)));
    seen.push(result.current.active);
  }
  expect(seen).toEqual(["one", "two", "three"]);

  const thread = scrollPane({ height: 1000, shown: 200 });
  const { follow, handleScroll, followingRef } = renderHook(() => useFollowBottom(ref(thread.el), ref(thread.el))).result.current;
  follow();
  handleScroll();
  expect([thread.el.scrollTop, followingRef.current]).toEqual([800, true]);
  expect(renderHook(() => useOverflowing(ref(thread.el))).result.current).toBe(false);
  renderHook(() => useActiveTabInView(ref(thread.el), "a"));
});

it("a strip says when its content is wider than itself, also once something is added to it", async () => {
  const strip = document.createElement("div");
  strip.append(document.createElement("b"));
  let width = 301;
  Object.defineProperties(strip, { clientWidth: { get: () => 300 }, scrollWidth: { get: () => width } });
  const { result } = renderHook(() => useOverflowing(ref(strip)));
  const seen = [result.current];
  width = 302;
  observers.resized(strip.children[0]);
  seen.push(result.current);
  width = 200;
  observers.resized(strip);
  seen.push(result.current);
  width = 400;
  await act(async () => strip.append(document.createElement("i")));
  seen.push(result.current);
  width = 300;
  observers.resized(strip.children[1]);
  seen.push(result.current);
  expect(seen).toEqual([false, true, false, true, false]);
  expect(renderHook(() => useOverflowing(ref(null))).result.current).toBe(false);
});
