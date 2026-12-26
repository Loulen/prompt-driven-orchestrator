import { renderHook, act } from "@testing-library/react";
import { describe, it, expect, beforeEach } from "vitest";
import {
  useResizableLayout,
  clampLayout,
  keepCollapsedWidth,
  type Layout,
} from "./useResizableLayout";

const PANEL_IDS = ["left", "center", "right"];

function makeLayout(left: number, center: number, right: number): Layout {
  return { left, center, right };
}

beforeEach(() => {
  localStorage.clear();
});

describe("clampLayout", () => {
  it("passes through sizes above minimum", () => {
    const result = clampLayout(makeLayout(20, 60, 20), 10);
    expect(result).toEqual(makeLayout(20, 60, 20));
  });

  it("clamps sizes below minimum and redistributes", () => {
    const result = clampLayout(makeLayout(3, 90, 7), 10);
    expect(result.left).toBeGreaterThanOrEqual(10);
    expect(result.right).toBeGreaterThanOrEqual(10);
    const sum = Object.values(result).reduce((a, b) => a + b, 0);
    expect(sum).toBeCloseTo(100, 0);
  });

  it("clamps all panels when all are below minimum", () => {
    const result = clampLayout(makeLayout(2, 3, 2), 10);
    Object.values(result).forEach((s) =>
      expect(s).toBeGreaterThanOrEqual(10),
    );
    const sum = Object.values(result).reduce((a, b) => a + b, 0);
    expect(sum).toBeCloseTo(100, 0);
  });
});

describe("useResizableLayout", () => {
  const defaults = makeLayout(15, 60, 25);

  it("returns default sizes when localStorage is empty", () => {
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    expect(result.current.defaultLayout).toEqual(defaults);
  });

  it("persists layout to localStorage on change", () => {
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );

    act(() => {
      result.current.onLayoutChanged(makeLayout(20, 55, 25));
    });

    const stored = JSON.parse(
      localStorage.getItem("pdo.layout.run") ?? "null",
    );
    expect(stored).toEqual(makeLayout(20, 55, 25));
  });

  it("restores layout from localStorage on mount", () => {
    localStorage.setItem(
      "pdo.layout.run",
      JSON.stringify(makeLayout(25, 50, 25)),
    );
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    expect(result.current.defaultLayout).toEqual(makeLayout(25, 50, 25));
  });

  it("uses separate keys for run and edit modes", () => {
    localStorage.setItem(
      "pdo.layout.run",
      JSON.stringify(makeLayout(20, 55, 25)),
    );
    localStorage.setItem(
      "pdo.layout.edit",
      JSON.stringify(makeLayout(30, 40, 30)),
    );

    const { result: runResult } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    const { result: editResult } = renderHook(() =>
      useResizableLayout("edit", PANEL_IDS, defaults),
    );

    expect(runResult.current.defaultLayout).toEqual(makeLayout(20, 55, 25));
    expect(editResult.current.defaultLayout).toEqual(makeLayout(30, 40, 30));
  });

  it("does not cross-contaminate modes on save", () => {
    const { result: runHook } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    const { result: editHook } = renderHook(() =>
      useResizableLayout("edit", PANEL_IDS, defaults),
    );

    act(() => {
      runHook.current.onLayoutChanged(makeLayout(22, 53, 25));
    });

    expect(localStorage.getItem("pdo.layout.run")).toBeTruthy();
    expect(localStorage.getItem("pdo.layout.edit")).toBeNull();

    act(() => {
      editHook.current.onLayoutChanged(makeLayout(30, 40, 30));
    });

    expect(
      JSON.parse(localStorage.getItem("pdo.layout.run")!),
    ).toEqual(makeLayout(22, 53, 25));
    expect(
      JSON.parse(localStorage.getItem("pdo.layout.edit")!),
    ).toEqual(makeLayout(30, 40, 30));
  });

  it("clamps stored sizes below minimum percentage", () => {
    localStorage.setItem(
      "pdo.layout.run",
      JSON.stringify(makeLayout(2, 94, 4)),
    );
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    Object.values(result.current.defaultLayout).forEach((s) =>
      expect(s).toBeGreaterThanOrEqual(5),
    );
  });

  it("ignores malformed localStorage data", () => {
    localStorage.setItem("pdo.layout.run", "not-json");
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    expect(result.current.defaultLayout).toEqual(defaults);
  });

  it("ignores stored object with missing panel ids", () => {
    localStorage.setItem(
      "pdo.layout.run",
      JSON.stringify({ left: 50, center: 50 }),
    );
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    expect(result.current.defaultLayout).toEqual(defaults);
  });

  it("exposes MIN_SIZE_PX as 100", () => {
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults),
    );
    expect(result.current.minSizePx).toBe(100);
  });
});

// #949: the right pane collapses on its own; its zero width is never persisted.
describe("keepCollapsedWidth", () => {
  const RIGHT = { panelId: "right", absorbInto: "center" };

  it("passes an expanded layout through", () => {
    expect(
      keepCollapsedWidth(makeLayout(15, 55, 30), makeLayout(15, 60, 25), RIGHT),
    ).toEqual(makeLayout(15, 55, 30));
  });

  it("keeps the last expanded width when the panel is collapsed", () => {
    expect(
      keepCollapsedWidth(makeLayout(15, 85, 0), makeLayout(15, 55, 30), RIGHT),
    ).toEqual(makeLayout(15, 55, 30));
  });

  it("still records another panel resized while collapsed", () => {
    expect(
      keepCollapsedWidth(makeLayout(20, 80, 0), makeLayout(15, 55, 30), RIGHT),
    ).toEqual(makeLayout(20, 50, 30));
  });

  it("keeps the panel's pixels when the window changed since its width was persisted", () => {
    // 30 % of a window 1000 px wide is 300 px: 24 % of a window 1250 px wide.
    expect(
      keepCollapsedWidth(makeLayout(15, 85, 0), makeLayout(15, 55, 30), RIGHT, 1000 / 1250),
    ).toEqual(makeLayout(15, 61, 24));
  });

  it("keeps the persisted layout when the canvas cannot give the width back", () => {
    const persisted = makeLayout(15, 55, 30);
    expect(keepCollapsedWidth(makeLayout(70, 30, 0), persisted, RIGHT)).toBe(
      persisted,
    );
  });
});

describe("useResizableLayout — collapsible panel (#949)", () => {
  const defaults = makeLayout(15, 60, 25);
  const RIGHT = { panelId: "right", absorbInto: "center" };

  it("never persists a collapsed width, and it survives a reload", () => {
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults, { collapsible: RIGHT }),
    );
    act(() => result.current.onLayoutChanged(makeLayout(15, 50, 35)));
    act(() => result.current.onLayoutChanged(makeLayout(15, 85, 0)));
    expect(JSON.parse(localStorage.getItem("pdo.layout.run")!)).toEqual(
      makeLayout(15, 50, 35),
    );
    expect(result.current.persistedSize("right")).toBe(35);

    const reloaded = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults, { collapsible: RIGHT }),
    );
    expect(reloaded.result.current.defaultLayout.right).toBe(35);
    expect(reloaded.result.current.persistedSize("right")).toBe(35);
  });
});

describe("useResizableLayout — a collapsed panel in a window resized meanwhile (CORE-595)", () => {
  const RIGHT = { panelId: "right", absorbInto: "center" };

  it("reopens at the pixels it had, not at its share of the old window", () => {
    let width = 1000;
    const viewport = () => width;
    // The inspector opens at 400 px in a window 1000 px wide, then the window grows.
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, makeLayout(20, 40, 40), { collapsible: RIGHT, groupWidth: viewport }),
    );
    width = 1250;
    expect(result.current.persistedSize("right")).toBe(32);
    act(() => result.current.onLayoutChanged(makeLayout(16, 84, 0)));
    expect(JSON.parse(localStorage.getItem("pdo.layout.run")!)).toEqual(makeLayout(16, 52, 32));
    expect(result.current.persistedSize("right")).toBe(32);
  });
});

describe("useResizableLayout — a collapsed width the canvas could not give back", () => {
  const RIGHT = { panelId: "right", absorbInto: "center" };

  it("stays in the shares of the window it was taken in", () => {
    let width = 1000;
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, makeLayout(20, 40, 40), { collapsible: RIGHT, groupWidth: () => width }),
    );
    width = 1250;
    // The canvas (3 %) cannot give the 32 % back: the layout stays, read at its old window.
    act(() => result.current.onLayoutChanged(makeLayout(97, 3, 0)));
    expect(result.current.persistedSize("right")).toBe(32);
    expect(result.current.persistedWidth()).toBe(1000);
    act(() => result.current.onLayoutChanged(makeLayout(16, 84, 0)));
    expect(result.current.persistedSize("right")).toBe(32);
    expect(result.current.persistedWidth()).toBe(1250);
  });
});

describe("useResizableLayout — two collapsible panels (CORE-481)", () => {
  const defaults = makeLayout(15, 60, 25);
  const BOTH = [
    { panelId: "left", absorbInto: "center" },
    { panelId: "right", absorbInto: "center" },
  ];

  it("keeps both expanded widths while the Runs list and the detail are collapsed", () => {
    const { result } = renderHook(() =>
      useResizableLayout("run", PANEL_IDS, defaults, { collapsible: BOTH }),
    );
    act(() => result.current.onLayoutChanged(makeLayout(20, 50, 30)));
    act(() => result.current.onLayoutChanged(makeLayout(0, 70, 30)));
    act(() => result.current.onLayoutChanged(makeLayout(0, 100, 0)));
    expect(JSON.parse(localStorage.getItem("pdo.layout.run")!)).toEqual(
      makeLayout(20, 50, 30),
    );
    expect(result.current.persistedSize("left")).toBe(20);
  });
});

describe("useResizableLayout — restore", () => {
  it("adapts a stored layout to this window, and leaves the defaults alone", () => {
    const defaults = makeLayout(15, 60, 25);
    const restore = (stored: Layout) => ({ ...stored, left: stored.left * 2, center: stored.center - stored.left });
    const { result: fresh } = renderHook(() => useResizableLayout("run", PANEL_IDS, defaults, { restore }));
    expect(fresh.current.defaultLayout).toEqual(defaults);

    localStorage.setItem("pdo.layout.run", JSON.stringify(makeLayout(10, 70, 20)));
    const { result } = renderHook(() => useResizableLayout("run", PANEL_IDS, defaults, { restore }));
    expect(result.current.defaultLayout).toEqual(makeLayout(20, 60, 20));
  });
});
