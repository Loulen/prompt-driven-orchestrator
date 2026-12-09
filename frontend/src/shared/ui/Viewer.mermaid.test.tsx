import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";

import type { MermaidSvg } from "./useMermaidSvg";

// jsdom cannot run mermaid (no getBBox): the render hook answers what each test sets.
let rendered: MermaidSvg = { status: "pending" };
const renderedSources: string[] = [];
vi.mock("./useMermaidSvg", () => ({
  useMermaidSvg: (source: string) => {
    renderedSources.push(source);
    return rendered;
  },
}));

import Viewer from "./Viewer";

const SVG = '<svg width="100%" style="max-width: 600px;" viewBox="0 0 600 400"><g/></svg>';
const zoomOf = () => Number(screen.getByTestId("viewer-content").getAttribute("data-zoom"));

/** A stage of `width` × `height` screen pixels (jsdom lays nothing out). */
function stageSize(width: number, height: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(height);
}

beforeEach(() => {
  rendered = { status: "ok", svg: SVG };
  renderedSources.length = 0;
});
afterEach(() => vi.restoreAllMocks());

describe("Viewer, a mermaid diagram", () => {
  it("redraws the diagram from its source, as a vector at its viewBox size, on a card", () => {
    stageSize(1200, 900);
    render(<Viewer visuals={[{ kind: "mermaid", source: "graph TD; A-->B" }]} index={0} onClose={() => {}} />);
    expect(renderedSources).toContain("graph TD; A-->B");
    const svg = screen.getByTestId("viewer-mermaid-svg");
    expect(svg.innerHTML).toContain("<svg");
    expect(svg.style.width).toBe("600px");
    expect(svg.style.height).toBe("400px");
    expect(screen.getByTestId("viewer-mermaid")).toHaveClass("bg-surface-1", "border-line");
  });

  it("opens fitted on the card: the diagram plus its padding and border, never past 100 %", () => {
    // The card is 600 + 2 × 25 = 650 wide, 400 + 50 = 450 high: it fits at 100 %.
    stageSize(1200, 900);
    render(<Viewer visuals={[{ kind: "mermaid", source: "graph TD; A-->B" }]} index={0} onClose={() => {}} />);
    expect(zoomOf()).toBeCloseTo(1, 3);
    expect(screen.getByTestId("viewer-content").style.visibility).toBe("");
  });

  it("shrinks a card larger than the stage to fit it", () => {
    stageSize(421, 900);
    render(<Viewer visuals={[{ kind: "mermaid", source: "graph TD; A-->B" }]} index={0} onClose={() => {}} />);
    // (421 − 2 × 48) / 650.
    expect(zoomOf()).toBeCloseTo(325 / 650, 3);
  });

  it("stays hidden while the diagram renders", () => {
    rendered = { status: "pending" };
    stageSize(1200, 900);
    render(<Viewer visuals={[{ kind: "mermaid", source: "graph TD; A-->B" }]} index={0} onClose={() => {}} />);
    expect(screen.getByTestId("viewer-content").style.visibility).toBe("hidden");
  });

  it("shows a diagram that fails as its raw source", () => {
    rendered = { status: "failed" };
    stageSize(1200, 900);
    render(<Viewer visuals={[{ kind: "mermaid", source: "not ::: mermaid" }]} index={0} onClose={() => {}} />);
    expect(screen.getByTestId("mermaid-error")).toHaveTextContent("not ::: mermaid");
    expect(screen.getByTestId("viewer-content").style.visibility).toBe("");
  });

  it("counts images and diagrams in one series", () => {
    render(
      <Viewer
        visuals={[
          { kind: "mermaid", source: "graph TD; A-->B" },
          { kind: "image", src: "/x.png" },
          { kind: "mermaid", source: "graph TD; C-->D" },
        ]}
        index={0}
        onClose={() => {}}
      />,
    );
    expect(screen.getByTestId("viewer-counter")).toHaveTextContent("1 of 3");
    expect(screen.getByTestId("viewer-mermaid")).toBeInTheDocument();
  });
});
