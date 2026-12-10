import { renderHook, act } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { useFollowBottom } from "./useFollowBottom";

let resized: (() => void) | null = null;
let observed: Element[] = [];

beforeEach(() => {
  resized = null;
  observed = [];
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(cb: () => void) {
        resized = cb;
      }
      observe(el: Element) {
        observed.push(el);
      }
      unobserve() {}
      disconnect() {}
    },
  );
});

function pane(scrollHeight: number, scrollTop: number, clientHeight: number) {
  const el = document.createElement("div");
  Object.defineProperty(el, "scrollHeight", { value: scrollHeight, configurable: true, writable: true });
  Object.defineProperty(el, "clientHeight", { value: clientHeight, configurable: true, writable: true });
  Object.defineProperty(el, "scrollTop", { value: scrollTop, configurable: true, writable: true });
  return el;
}

function setup(scrollHeight: number, scrollTop: number, clientHeight: number) {
  const el = pane(scrollHeight, scrollTop, clientHeight);
  const content = document.createElement("div");
  const { result } = renderHook(() => useFollowBottom({ current: el }, { current: content }));
  return { el, content, result };
}

describe("useFollowBottom", () => {
  it("watches both the pane and its content", () => {
    const { el, content } = setup(1000, 800, 200);
    expect(observed).toEqual([el, content]);
  });

  it("a reader at the bottom follows a component that grows once drawn", () => {
    const { el } = setup(1000, 800, 200);
    Object.defineProperty(el, "scrollHeight", { value: 1400 });
    act(() => resized?.());
    expect(el.scrollTop).toBe(1400);
  });

  it("stays at the bottom when the pane shrinks under the reader (a phone's keyboard)", () => {
    const { el, result } = setup(1000, 800, 200);
    Object.defineProperty(el, "clientHeight", { value: 100 });
    act(() => resized?.());
    expect(el.scrollTop).toBe(1000);
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(true);
  });

  it("keeps following when a component grew between its scroll to the bottom and that scroll's event", () => {
    const { el, result } = setup(1000, 800, 200);
    act(() => result.current.follow());
    // The scroll event lands after a component grew: the pane measures 400 px above the bottom.
    Object.defineProperty(el, "scrollHeight", { value: 1400 });
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(true);
    act(() => resized?.());
    expect(el.scrollTop).toBe(1400);
  });

  it("stops following when the reader scrolls up from where it put them", () => {
    const { el, result } = setup(1000, 800, 200);
    act(() => result.current.follow());
    el.scrollTop = 600;
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(false);
    el.scrollTop = 700;
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(false);
  });

  it("scrollTo places the reader and counts as its own scroll", () => {
    const { el, result } = setup(1000, 800, 200);
    act(() => result.current.scrollTo(500));
    expect(el.scrollTop).toBe(500);
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(true);
    el.scrollTop = 400;
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(false);
  });

  it("reads its own scroll's event snapped a fraction of a pixel lower as its own", () => {
    const { el, result } = setup(1000, 800, 200);
    act(() => result.current.follow());
    Object.defineProperty(el, "scrollHeight", { value: 1400 });
    el.scrollTop = 999.67; // follow left it at 1000 (this pane does not clamp)
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(true);
  });

  it("leaves a reader who scrolled up where they are", () => {
    const { el, result } = setup(1000, 300, 200);
    act(() => result.current.handleScroll());
    expect(result.current.followingRef.current).toBe(false);
    Object.defineProperty(el, "scrollHeight", { value: 1400 });
    act(() => resized?.());
    expect(el.scrollTop).toBe(300);
  });

  it("follow brings the reader back down and keeps them there", () => {
    const { el, result } = setup(1000, 300, 200);
    act(() => result.current.handleScroll());
    act(() => result.current.follow());
    expect(el.scrollTop).toBe(1000);
    expect(result.current.followingRef.current).toBe(true);
    Object.defineProperty(el, "scrollHeight", { value: 1200 });
    act(() => resized?.());
    expect(el.scrollTop).toBe(1200);
  });

  it("reveal keeps the bottom when the line fits above it", () => {
    const { el, result } = setup(1000, 300, 200);
    const line = document.createElement("article");
    line.getBoundingClientRect = () => ({ top: 650 }) as DOMRect; // 950 in the thread
    act(() => result.current.reveal(line));
    expect(el.scrollTop).toBe(800);
    expect(result.current.followingRef.current).toBe(true);
  });

  it("reveal puts a line at the top when what follows it fills the pane", () => {
    const { el, result } = setup(1000, 300, 200);
    const line = document.createElement("article");
    line.getBoundingClientRect = () => ({ top: 300 }) as DOMRect; // 600 in the thread
    act(() => result.current.reveal(line));
    expect(el.scrollTop).toBe(592);
    expect(result.current.followingRef.current).toBe(false);
  });

  it("reveal reads a line's place in CSS pixels under the app's zoom", () => {
    const { el, result } = setup(1000, 300, 200);
    Object.defineProperty(el, "currentCSSZoom", { configurable: true, value: 1.25 });
    const line = document.createElement("article");
    line.getBoundingClientRect = () => ({ top: 375 }) as DOMRect; // 300 CSS px under the pane's top: 600 in the thread
    act(() => result.current.reveal(line));
    expect(el.scrollTop).toBe(592);
  });

  it("tells its caller each resize, after following it", () => {
    const el = pane(1000, 800, 200);
    const seen: number[] = [];
    renderHook(() => useFollowBottom({ current: el }, { current: document.createElement("div") }, () => seen.push(el.scrollTop)));
    Object.defineProperty(el, "scrollHeight", { value: 1300 });
    act(() => resized?.());
    expect(seen).toEqual([1300]);
  });
});
