import { act, fireEvent, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DiffFile } from "../../shared/generated/DiffFile";
import { useReviewLayout } from "./useReviewLayout";

const FILES: DiffFile[] = [];

describe("keepInView: an open box while the cards of a new diff settle (CORE-725)", () => {
  /** The cards grow: what the browser tells the page. */
  let grow: () => void;
  const watching = vi.fn();
  beforeEach(() => {
    watching.mockClear();
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(onResize: () => void) {
          grow = onResize;
          watching(true);
        }
        observe() {}
        disconnect() {
          grow = () => {};
          watching(false);
        }
      },
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  });

  function hold() {
    const editor = document.body.appendChild(document.createElement("div"));
    const field = editor.appendChild(document.createElement("textarea"));
    const scrolled = vi.fn();
    editor.scrollIntoView = scrolled;
    const hook = renderHook(() => useReviewLayout(FILES));
    act(() => hook.result.current.keepInView(() => editor));
    expect(scrolled).toHaveBeenCalledTimes(1);
    return { field, scrolled, hook };
  }

  it("follows the box at each growth, typing in it included", () => {
    const { field, scrolled } = hold();
    grow();
    fireEvent.keyDown(field, { key: "a" });
    grow();
    expect(scrolled).toHaveBeenCalledTimes(3);
  });

  it.each([
    ["the wheel", () => fireEvent.wheel(document.body)],
    ["a click", () => fireEvent.pointerDown(document.body)],
    ["a key outside the box", () => fireEvent.keyDown(document.body, { key: "j" })],
  ])("%s leaves the page to the reader", (_, move) => {
    const { scrolled } = hold();
    move();
    grow();
    expect(scrolled).toHaveBeenCalledTimes(1);
  });

  it("stops with the page", () => {
    const { hook } = hold();
    hook.unmount();
    expect(watching).toHaveBeenLastCalledWith(false);
  });
});
