import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { Position, ReactFlowProvider } from "@xyflow/react";
import { conditionPillWidth } from "../../lib/edgeLabels";
import OrthogonalEdge, { type OrthogonalEdgeData } from "./OrthogonalEdge";

vi.mock("@xyflow/react", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@xyflow/react")>()),
  EdgeLabelRenderer: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));

afterEach(cleanup);

/** A straight wire of 600 px from (`x`, `y`), with its pill. */
function wire(edgeIndex: number, x: number, y: number, data: Partial<OrthogonalEdgeData>) {
  const ends = { sourceX: x, sourceY: y, targetX: x + 600, targetY: y, sourcePosition: Position.Right, targetPosition: Position.Left };
  return (
    <OrthogonalEdge
      key={edgeIndex}
      {...({ id: `e-${edgeIndex}`, source: `s${edgeIndex}`, target: `t${edgeIndex}`, ...ends } as unknown as React.ComponentProps<typeof OrthogonalEdge>)}
      data={{ edgeIndex, isConditional: true, isElse: false, strokeColor: "grey", dashed: false, ...data } as OrthogonalEdgeData}
    />
  );
}
const canvas = (...wires: React.ReactNode[]) => <ReactFlowProvider><svg>{wires}</svg></ReactFlowProvider>;

function box(edgeIndex: number) {
  const pill = screen.getByTestId(`edge-condition-label-e-${edgeIndex}`);
  const [, x, y] = /translate\((-?[\d.]+)px, (-?[\d.]+)px\)/.exec(pill.style.transform)!.map(Number);
  const width = conditionPillWidth(pill.textContent ?? "");
  return { left: x - width / 2, right: x + width / 2, top: y - 8, bottom: y + 8 };
}
function overlap(i: number, j: number) {
  const [a, b] = [box(i), box(j)];
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

describe("« limit reached » and the pills the canvas places by itself", () => {
  const PASS = { label: "verdict = PASS" };
  const LIMIT = { label: "limit reached", isLimit: true };
  // Its first spot, under the wire at a fifth of it, is where the pill of the exit sits.
  const [exit, limit] = [wire(0, 0, 0, PASS), wire(1, 180, -30, LIMIT)];

  it("keeps off the pill of another edge, whichever is drawn first", () => {
    render(canvas(exit, limit));
    expect(overlap(0, 1)).toBe(false);
    cleanup();
    render(canvas(limit, exit));
    expect(overlap(0, 1)).toBe(false);
  });

  it("the other pill does not move for it", () => {
    render(canvas(exit));
    const alone = box(0);
    cleanup();
    render(canvas(exit, limit));
    expect(box(0)).toEqual(alone);
  });

  it("follows the other pill when it moves, and takes its own spot back when it is gone", () => {
    const { rerender } = render(canvas(limit));
    const alone = box(1);
    rerender(canvas(limit, exit));
    expect(box(1)).not.toEqual(alone);
    rerender(canvas(limit, wire(0, 0, 300, PASS)));
    expect(box(1)).toEqual(alone);
    rerender(canvas(limit, exit));
    rerender(canvas(limit));
    expect(box(1)).toEqual(alone);
  });

  it("two of them keep off each other", () => {
    render(canvas(limit, wire(2, 180, -30, LIMIT)));
    expect(overlap(1, 2)).toBe(false);
  });

  it("is not moved by the pills of another canvas", () => {
    render(canvas(limit));
    const alone = box(1);
    render(canvas(exit));
    expect(box(1)).toEqual(alone);
  });
});
