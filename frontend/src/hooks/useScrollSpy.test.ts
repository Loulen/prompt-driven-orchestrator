import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useScrollSpy } from "./useScrollSpy";

const IDS = ["first", "second", "third"] as const;

/** A page whose sections all measure at the top: a free pick lights the first. */
function page(): HTMLDivElement {
  const container = document.createElement("div");
  const content = document.createElement("div");
  for (const id of IDS) {
    const section = document.createElement("section");
    section.dataset.sectionId = id;
    content.appendChild(section);
  }
  container.appendChild(content);
  document.body.appendChild(container);
  return container;
}

describe("useScrollSpy", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = "";
  });

  it("holds a settled jump until the person scrolls themself (CORE-382 FP)", () => {
    const container = page();
    const ref = { current: container };
    const { result } = renderHook(() => useScrollSpy(IDS, ref, true));
    act(() => result.current.scrollTo("third"));
    act(() => {
      vi.advanceTimersByTime(700);
    });
    expect(result.current.active).toBe("third");

    // A scroll the page made (content growing, anchoring): the jump stays lit.
    act(() => {
      container.dispatchEvent(new Event("scroll"));
    });
    expect(result.current.active).toBe("third");

    // The person's own gesture hands the pick back to the spy.
    act(() => {
      container.dispatchEvent(new Event("wheel"));
      container.dispatchEvent(new Event("scroll"));
    });
    expect(result.current.active).toBe("first");
  });

  it("lets a scroll key hand the pick back wherever the focus is", () => {
    const container = page();
    const ref = { current: container };
    const { result } = renderHook(() => useScrollSpy(IDS, ref, true));
    act(() => result.current.scrollTo("third"));
    act(() => {
      vi.advanceTimersByTime(700);
    });
    act(() => {
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
      container.dispatchEvent(new Event("scroll"));
    });
    expect(result.current.active).toBe("third");
    act(() => {
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "PageDown", bubbles: true }));
      container.dispatchEvent(new Event("scroll"));
    });
    expect(result.current.active).toBe("first");
  });
});
