import { render, screen, fireEvent, act } from "@testing-library/react";
import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";

import type { MermaidSvg } from "./useMermaidSvg";

// jsdom cannot run mermaid (no getBBox): the render hook answers what each test sets.
let rendered: MermaidSvg = { status: "pending" };
vi.mock("./useMermaidSvg", () => ({ useMermaidSvg: () => rendered }));

import ZoomableMermaid from "./ZoomableMermaid";
import { HINT_MS, MAX_BLOCK_HEIGHT, blockHeight, svgNaturalSize } from "./mermaidBlock";

const SVG = '<svg id="m" width="100%" style="max-width: 800px;" viewBox="-8 -8 800 1200"><g/></svg>';
const diagram = () => screen.getByTestId("mermaid-diagram");
const greyed = (name: string) => screen.getByRole("button", { name }).getAttribute("aria-disabled") === "true";

/** A stage of `width` × `height` screen pixels (jsdom lays nothing out). */
function stageSize(width: number, height: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(height);
}

beforeEach(() => {
  rendered = { status: "ok", svg: SVG };
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("svgNaturalSize", () => {
  it("reads the size off the root viewBox", () => {
    expect(svgNaturalSize(SVG)).toEqual({ width: 800, height: 1200 });
    expect(svgNaturalSize('<svg viewBox="0,0,120,40"></svg>')).toEqual({ width: 120, height: 40 });
  });

  it("is null without a usable viewBox", () => {
    expect(svgNaturalSize("<svg></svg>")).toBeNull();
    expect(svgNaturalSize('<svg viewBox="0 0 0 10"></svg>')).toBeNull();
  });
});

describe("blockHeight", () => {
  it("is the natural height of a small diagram, never enlarged", () => {
    expect(blockHeight({ width: 200, height: 100 }, 600, MAX_BLOCK_HEIGHT)).toBe(124);
  });

  it("follows the diagram shrunk to the column's width", () => {
    // 1176 / 1200 of 400 = 392, plus the margins.
    expect(blockHeight({ width: 1200, height: 400 }, 1200, MAX_BLOCK_HEIGHT)).toBe(416);
  });

  it("is capped for a tall diagram", () => {
    expect(blockHeight({ width: 800, height: 1200 }, 600, MAX_BLOCK_HEIGHT)).toBe(MAX_BLOCK_HEIGHT);
  });
});

describe("ZoomableMermaid", () => {
  it("shows an invalid diagram as raw code, with no frame and no bar", () => {
    rendered = { status: "failed" };
    render(<ZoomableMermaid source="not ::: mermaid" />);
    expect(screen.getByTestId("mermaid-error")).toHaveTextContent("not ::: mermaid");
    expect(screen.queryByTestId("mermaid-zoom")).not.toBeInTheDocument();
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });

  it("holds an empty busy frame while the diagram renders", () => {
    rendered = { status: "pending" };
    const { container } = render(<ZoomableMermaid source="graph TD; A-->B" />);
    expect(container.querySelector(".mermaid-block[aria-busy='true']")).not.toBeNull();
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });

  it("draws the diagram at its natural size in a frame capped in height", () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    expect(diagram().innerHTML).toContain("<g>");
    expect(diagram().style.width).toBe("800px");
    expect(diagram().style.height).toBe("1200px");
    expect(screen.getByTestId("mermaid-zoom-stage").style.height).toBe(`${MAX_BLOCK_HEIGHT}px`);
  });

  it("opens fitted: Fit and Zoom out greyed, every button on the Tab path", () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    const bar = screen.getByRole("toolbar", { name: "Diagram zoom" });
    // [Fit][Zoom in][Zoom out], the canvas bar's order.
    expect([...bar.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"))).toEqual([
      "Fit",
      "Zoom in",
      "Zoom out",
    ]);
    expect(greyed("Fit")).toBe(true);
    expect(greyed("Zoom out")).toBe(true);
    expect(greyed("Zoom in")).toBe(false);
    bar.querySelectorAll("button").forEach((b) => expect(b).not.toBeDisabled());
    // 396 / 1200 of the stage's room: the whole diagram.
    expect(Number(diagram().getAttribute("data-zoom"))).toBeCloseTo(396 / 1200, 3);
  });

  it("zooms with + and −, and Fit brings the whole diagram back", async () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    const fitted = Number(diagram().getAttribute("data-zoom"));

    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Zoom in" })));
    expect(Number(diagram().getAttribute("data-zoom"))).toBeCloseTo(fitted * 1.2, 3);
    expect(greyed("Fit")).toBe(false);
    expect(greyed("Zoom out")).toBe(false);

    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Zoom out" })));
    expect(Number(diagram().getAttribute("data-zoom"))).toBeCloseTo(fitted, 3);

    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Zoom in" })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Fit" })));
    expect(Number(diagram().getAttribute("data-zoom"))).toBeCloseTo(fitted, 3);
    expect(greyed("Fit")).toBe(true);
  });

  it("stops at × 4 the fitted view", async () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    const fitted = Number(diagram().getAttribute("data-zoom"));
    for (let i = 0; i < 12; i++) {
      await act(async () => fireEvent.click(screen.getByRole("button", { name: "Zoom in" })));
    }
    expect(Number(diagram().getAttribute("data-zoom"))).toBeCloseTo(fitted * 4, 3);
    expect(greyed("Zoom in")).toBe(true);
  });

  it("leaves a plain wheel to the page and shows how to zoom, for a moment", () => {
    vi.useFakeTimers();
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    const zoom = diagram().getAttribute("data-zoom");
    const wheel = new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true });
    act(() => {
      diagram().dispatchEvent(wheel);
    });
    expect(wheel.defaultPrevented).toBe(false);
    expect(diagram().getAttribute("data-zoom")).toBe(zoom);
    expect(screen.getByTestId("mermaid-zoom-hint")).toHaveTextContent("Pinch or Ctrl + scroll to zoom");
    act(() => {
      vi.advanceTimersByTime(HINT_MS);
    });
    expect(screen.getByTestId("mermaid-zoom-hint")).toHaveTextContent("");
  });

  it("keeps a Ctrl + wheel over the bar from zooming the page", () => {
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    const wheel = new WheelEvent("wheel", { deltaY: -100, ctrlKey: true, bubbles: true, cancelable: true });
    act(() => {
      screen.getByRole("toolbar").dispatchEvent(wheel);
    });
    expect(wheel.defaultPrevented).toBe(true);
    expect(screen.getByTestId("mermaid-zoom-hint")).toHaveTextContent("");
  });

  it("ends the bar on Expand, after a separator, when the diagram belongs to a series", () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    const open = vi.fn();
    render(<ZoomableMermaid source="graph TD; A-->B" series={{ register: () => () => {}, open }} />);
    const bar = screen.getByRole("toolbar", { name: "Diagram zoom" });
    expect([...bar.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"))).toEqual([
      "Fit",
      "Zoom in",
      "Zoom out",
      "Expand",
    ]);
    const expand = screen.getByRole("button", { name: "Expand" });
    expand.focus();
    expect(document.activeElement).toBe(expand);
    fireEvent.click(expand);
    expect(open).toHaveBeenCalledTimes(1);
  });

  it("joins the series while it renders, stays once rendered, and leaves it when gone", () => {
    const leave = vi.fn();
    const register = vi.fn(() => leave);
    const series = { register, open: () => {} };
    rendered = { status: "pending" };
    const { rerender, unmount } = render(<ZoomableMermaid source="graph TD; A-->B" series={series} />);
    expect(register).toHaveBeenCalledTimes(1);
    rendered = { status: "ok", svg: SVG };
    rerender(<ZoomableMermaid source="graph TD; A-->B" series={series} />);
    expect(register).toHaveBeenCalledTimes(1);
    expect(leave).not.toHaveBeenCalled();
    unmount();
    expect(leave).toHaveBeenCalledTimes(1);
  });

  it("leaves the series when the render fails", () => {
    const leave = vi.fn();
    const series = { register: vi.fn(() => leave), open: () => {} };
    rendered = { status: "pending" };
    const { rerender } = render(<ZoomableMermaid source="graph TD; A-->B" series={series} />);
    rendered = { status: "failed" };
    rerender(<ZoomableMermaid source="graph TD; A-->B" series={series} />);
    expect(leave).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Expand" })).not.toBeInTheDocument();
  });

  it("never joins the series nor offers Expand when the diagram is invalid", () => {
    rendered = { status: "failed" };
    const register = vi.fn(() => () => {});
    render(<ZoomableMermaid source="not ::: mermaid" series={{ register, open: () => {} }} />);
    expect(register).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Expand" })).not.toBeInTheDocument();
  });

  it("offers no Expand outside a series", () => {
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    expect(screen.queryByRole("button", { name: "Expand" })).not.toBeInTheDocument();
  });

  it("draws a diagram without a viewBox as the plain, unzoomable diagram", () => {
    rendered = { status: "ok", svg: "<svg><g/></svg>" };
    render(<ZoomableMermaid source="graph TD; A-->B" />);
    expect(diagram().innerHTML).toContain("<g>");
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });

  it("leaves no late state update once gone (d3 ends a wheel gesture on a timer)", () => {
    vi.useFakeTimers();
    stageSize(600, MAX_BLOCK_HEIGHT);
    const { unmount } = render(<ZoomableMermaid source="graph TD; A-->B" />);
    fireEvent.wheel(screen.getByTestId("mermaid-zoom-stage"), { deltaY: -100, ctrlKey: true });
    unmount();
    // A test environment torn down: React would read `window` to schedule an update.
    vi.stubGlobal("window", undefined);
    try {
      expect(() => vi.advanceTimersByTime(1000)).not.toThrow();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("re-renders in a new palette without losing the frame", () => {
    stageSize(600, MAX_BLOCK_HEIGHT);
    const { rerender } = render(<ZoomableMermaid source="graph TD; A-->B" />);
    const frame = screen.getByTestId("mermaid-zoom");
    rendered = { status: "ok", svg: SVG.replace("<g/>", '<g class="dark"/>') };
    rerender(<ZoomableMermaid source="graph TD; A-->B" />);
    expect(screen.getByTestId("mermaid-zoom")).toBe(frame);
    expect(diagram().innerHTML).toContain('class="dark"');
  });
});
