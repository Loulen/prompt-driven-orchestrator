import { act, fireEvent } from "@testing-library/react";
import { vi } from "vitest";
import { settle } from "./daemon";

/**
 * jsdom draws nothing: a scrolled list has no size there. Give the pane `paneSelector` 300 px on screen and
 * each of its `rowSelector` 100 px, so that a scenario scrolls it as a reader does. Before the pane mounts.
 */
export function drawScroller(paneSelector: string, rowSelector: string) {
  const tops = new WeakMap<Element, number>();
  const is = (el: Element) => el.matches(paneSelector);
  const rows = (el: Element) => [...el.querySelectorAll(rowSelector)];
  const height = (el: Element) => rows(el).length * 100;
  const read = (name: "scrollHeight" | "clientHeight" | "scrollTop", get: (el: Element) => number) =>
    vi.spyOn(Element.prototype, name, "get").mockImplementation(function (this: Element) {
      return is(this) ? get(this) : 0;
    });
  read("scrollHeight", height);
  read("clientHeight", () => 300);
  read("scrollTop", (el) => tops.get(el) ?? 0);
  vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation(function (this: Element, value: number) {
    tops.set(this, Math.max(0, Math.min(value, height(this) - 300)));
  });
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
    const pane = this.closest(paneSelector);
    return pane ? Math.max(0, rows(pane).indexOf(this)) * 100 : 0;
  });
  const pane = () => document.querySelector(paneSelector)!;
  return {
    /** The first and the last row on screen, by what they say. */
    shows: () => {
      const all = rows(pane()).map((row) => row.textContent);
      const from = Math.round(pane().scrollTop / 100);
      return [all[from], all[Math.min(all.length, from + 3) - 1]];
    },
    /** The reader scrolls: `row` comes at the top. */
    to: async (row: number) => {
      act(() => void (pane().scrollTop = row * 100));
      fireEvent.scroll(pane());
      await settle(20);
      await settle(20);
    },
  };
}
