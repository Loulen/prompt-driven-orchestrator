import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { PAGE_MODE_STORAGE_KEY } from "../lib/pageMode";
import { resetPageMode, usePageMode } from "./usePageMode";

const resizeTo = (width: number) => {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
  act(() => void window.dispatchEvent(new Event("resize")));
};

afterEach(() => {
  localStorage.clear();
  resetPageMode();
  resizeTo(1024);
});

describe("usePageMode", () => {
  it("follows the width while nothing was chosen", () => {
    resizeTo(1400);
    const { result } = renderHook(() => usePageMode());
    expect(result.current.mode).toBe("canvas");
    resizeTo(390);
    expect(result.current.mode).toBe("chat");
  });

  it("keeps a choice on the device, whatever the width", () => {
    resizeTo(1400);
    const { result, unmount } = renderHook(() => usePageMode());
    act(() => result.current.setMode("chat"));
    expect(result.current.mode).toBe("chat");
    expect(localStorage.getItem(PAGE_MODE_STORAGE_KEY)).toBe("chat");
    unmount();
    // A reload reads it back.
    expect(renderHook(() => usePageMode()).result.current.mode).toBe("chat");
    resizeTo(390);
    const next = renderHook(() => usePageMode());
    act(() => next.result.current.setMode("canvas"));
    expect(next.result.current.mode).toBe("canvas");
  });
});
