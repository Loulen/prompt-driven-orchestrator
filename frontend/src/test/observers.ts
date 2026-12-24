import { act } from "@testing-library/react";
import { vi } from "vitest";

/**
 * jsdom lays nothing out: neither `ResizeObserver` nor `IntersectionObserver` ever speaks. These keep what
 * they watch, and speak when the scenario says so. Give them back with `vi.unstubAllGlobals()`.
 */
export function fakeObservers() {
  const live = new Set<{ run: () => void; watched: Set<Element>; kind: string; options?: unknown }>();
  const kindOf = (kind: string) =>
    class {
      private readonly me;
      constructor(run: () => void, options?: unknown) {
        this.me = { run, watched: new Set<Element>(), kind, options };
        live.add(this.me);
      }
      observe = (el: Element) => void this.me.watched.add(el);
      unobserve = (el: Element) => void this.me.watched.delete(el);
      disconnect = () => void live.delete(this.me);
    };
  vi.stubGlobal("ResizeObserver", kindOf("resize"));
  vi.stubGlobal("IntersectionObserver", kindOf("intersection"));
  const tell = (kind: string) => (el: Element) => {
    act(() => [...live].filter((o) => o.kind === kind && o.watched.has(el)).forEach((o) => o.run()));
  };
  return {
    /** This element changed size: who watches it is told. */
    resized: tell("resize"),
    crossed: tell("intersection"),
    /** How many still listen. */
    left: () => live.size,
  };
}

/** A pane as a browser scrolls it: `scrollTop` stops at the end of what there is, and stays where it is when more comes. */
export function scrollPane({ height, shown, at = 0 }: { height: number; shown: number; at?: number }) {
  const el = document.createElement("div");
  const size = { height, shown, at };
  const end = () => Math.max(0, size.height - size.shown);
  Object.defineProperties(el, {
    scrollHeight: { get: () => size.height },
    clientHeight: { get: () => size.shown },
    scrollTop: { get: () => Math.min(size.at, end()), set: (to: number) => (size.at = Math.max(0, Math.min(to, end()))) },
  });
  document.body.append(el);
  return { el, size };
}
