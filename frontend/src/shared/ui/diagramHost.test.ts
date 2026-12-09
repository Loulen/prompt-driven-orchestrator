// CORE-427: « the first visible diagram », the one the Agrandir shortcut aims at.
import { describe, expect, it } from "vitest";
import { firstVisible, withOwnId, type Span } from "./diagramHost";

const view: Span = { top: 100, bottom: 500 };
const pick = (boxes: Span[]) => firstVisible(boxes, (b) => b, view);

describe("firstVisible", () => {
  it("is null without diagrams", () => {
    expect(pick([])).toBeNull();
  });

  it("is the highest of the diagrams that cross the view", () => {
    const a = { top: 300, bottom: 400 };
    const b = { top: 150, bottom: 250 };
    const c = { top: 450, bottom: 700 };
    expect(pick([a, b, c])).toBe(b);
  });

  it("counts a diagram scrolled partly out of view at the top", () => {
    const partly = { top: 20, bottom: 120 };
    const below = { top: 200, bottom: 300 };
    expect(pick([below, partly])).toBe(partly);
  });

  it("skips the diagrams scrolled out of view, above and below", () => {
    const above = { top: -300, bottom: 100 };
    const below = { top: 500, bottom: 800 };
    expect(pick([above, below])).toBeNull();
    const inView = { top: 480, bottom: 600 };
    expect(pick([above, inView, below])).toBe(inView);
  });

  it("skips a diagram that is not laid out", () => {
    expect(pick([{ top: 0, bottom: 0 }])).toBeNull();
  });

  it("keeps the document order between diagrams at the same height", () => {
    const first = { top: 200, bottom: 300 };
    const second = { top: 200, bottom: 300 };
    expect(pick([first, second])).toBe(first);
  });
});

describe("withOwnId", () => {
  it("renames the SVG's id and every reference to it, not a longer id", () => {
    const svg = '<svg id="mermaid-r1"><style>#mermaid-r1 .node{}</style><marker id="mermaid-r1_flowchart-pointEnd"/><g id="mermaid-r10"/></svg>';
    expect(withOwnId(svg, "mermaid-r1", "large")).toBe(
      '<svg id="mermaid-r1-large"><style>#mermaid-r1-large .node{}</style><marker id="mermaid-r1-large_flowchart-pointEnd"/><g id="mermaid-r10"/></svg>',
    );
  });

  it("leaves the SVG as it is without an id", () => {
    expect(withOwnId("<svg/>", "", "large")).toBe("<svg/>");
  });
});
