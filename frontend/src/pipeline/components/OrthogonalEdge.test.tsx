import { render, act, fireEvent } from "@testing-library/react";
import { describe, it, expect, afterEach, vi } from "vitest";
import { ReactFlowProvider } from "@xyflow/react";
import OrthogonalEdge, { type OrthogonalEdgeData } from "./OrthogonalEdge";
import { useEditStore } from "../store/editStore";

// EdgeLabelRenderer portals into the `.react-flow__edgelabel-renderer` div of a
// mounted <ReactFlow>, which doesn't exist under a bare provider. Render its
// children inline instead so the segment handles land in the test container.
vi.mock("@xyflow/react", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@xyflow/react")>();
  return {
    ...actual,
    EdgeLabelRenderer: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  };
});

// OrthogonalEdge reads the selection from the global edit store (the same
// source of truth the edge detail panel keys off). Reset it between tests so an
// edge is never accidentally rendered "selected".
afterEach(() => {
  useEditStore.getState().setSelection({ kind: "none", id: null });
});

function Wrapper({ children }: { children: React.ReactNode }) {
  return <ReactFlowProvider>{children}</ReactFlowProvider>;
}

function edgeProps(edgeIndex: number, data?: Partial<OrthogonalEdgeData>) {
  return {
    id: `e-${edgeIndex}`,
    source: "a",
    target: "b",
    sourceX: 0,
    sourceY: 0,
    targetX: 100,
    targetY: 0,
    markerEnd: "",
    data: {
      edgeIndex,
      mode: null,
      waypoints: null,
      isConditional: false,
      isElse: false,
      // Derivation now hands every edge the grey default; selection recolors it.
      strokeColor: "var(--text-3)",
      dashed: false,
      ...data,
    },
  } as unknown as Parameters<typeof OrthogonalEdge>[0];
}

// The visible stroke lives on xyflow's BaseEdge `<path class="react-flow__edge-path">`.
function edgeStroke(container: HTMLElement): string {
  const path = container.querySelector<SVGPathElement>(".react-flow__edge-path");
  if (!path) throw new Error("edge path not found");
  return path.style.stroke;
}

describe("OrthogonalEdge selection color (#177)", () => {
  it("renders grey when no edge is selected", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    expect(edgeStroke(container)).toContain("--cv-edge");
    expect(edgeStroke(container)).not.toContain("--selected-edge");
  });

  it("turns pastel orange when this edge is the selected one", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(edgeStroke(container)).toContain("--selected-edge");
  });

  it("restores grey when the edge is deselected", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(edgeStroke(container)).toContain("--selected-edge");
    act(() => {
      useEditStore.getState().setSelection({ kind: "none", id: null });
    });
    expect(edgeStroke(container)).toContain("--cv-edge");
    expect(edgeStroke(container)).not.toContain("--selected-edge");
  });

  it("only the selected edge is orange — a different selected index leaves this one grey", () => {
    // The store holds at most one selection, so at most one edge is ever orange.
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 3 });
    });
    expect(edgeStroke(container)).toContain("--cv-edge");
    expect(edgeStroke(container)).not.toContain("--selected-edge");
  });

  it("a selected conditional/end edge is orange too — selection overrides any base color", () => {
    const { container } = render(
      <OrthogonalEdge {...edgeProps(0, { isConditional: true, dashed: true })} />,
      { wrapper: Wrapper },
    );
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(edgeStroke(container)).toContain("--selected-edge");
  });
});

// Segment handles live in EdgeLabelRenderer as divs tagged
// `edge-seg-handle-<edgeId>-<segmentIndex>`.
function handleCount(container: HTMLElement): number {
  return container.querySelectorAll('[data-testid^="edge-seg-handle-"]').length;
}

describe("OrthogonalEdge segment-handle visibility (#178)", () => {
  it("renders no handles when the edge is not selected", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    expect(handleCount(container)).toBe(0);
  });

  it("renders handles while the edge is selected, even without hover", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(handleCount(container)).toBeGreaterThan(0);
  });

  it("removes the handles immediately on deselect", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(handleCount(container)).toBeGreaterThan(0);
    act(() => {
      useEditStore.getState().setSelection({ kind: "none", id: null });
    });
    expect(handleCount(container)).toBe(0);
  });

  it("shows no handles on hover of an unselected edge", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    const hit = container.querySelector('[data-testid="orthogonal-edge-hit-e-0"]');
    if (!hit) throw new Error("hit path not found");
    fireEvent.mouseEnter(hit);
    expect(handleCount(container)).toBe(0);
    // And nothing lingers after the mouse leaves either.
    fireEvent.mouseLeave(hit);
    expect(handleCount(container)).toBe(0);
  });

  it("hides handles on a deselected manual-mode edge", () => {
    const { container } = render(
      <OrthogonalEdge
        {...edgeProps(0, { mode: "manual", waypoints: [{ x: 50, y: 40 }] })}
      />,
      { wrapper: Wrapper },
    );
    expect(handleCount(container)).toBe(0);
  });

  it("shows handles on a selected manual-mode edge", () => {
    const { container } = render(
      <OrthogonalEdge
        {...edgeProps(0, { mode: "manual", waypoints: [{ x: 50, y: 40 }] })}
      />,
      { wrapper: Wrapper },
    );
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    });
    expect(handleCount(container)).toBeGreaterThan(0);
  });

  it("a different selected edge index keeps this edge's handles hidden", () => {
    const { container } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    act(() => {
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 3 });
    });
    expect(handleCount(container)).toBe(0);
  });
});

// CORE-88: an edge naming an output its source no longer declares.
describe("OrthogonalEdge — a broken edge (CORE-88)", () => {
  it("draws red and dashed, names the absent port and deletes in one click", () => {
    const deleteEdge = vi.fn();
    const original = useEditStore.getState().deleteEdge;
    useEditStore.setState({ deleteEdge });
    try {
      const { container, getByTestId } = render(
        <OrthogonalEdge {...edgeProps(2, { missingPorts: ["draft"] })} />,
        { wrapper: Wrapper },
      );
      expect(edgeStroke(container)).toContain("--color-st-failed");
      const path = container.querySelector<SVGPathElement>(".react-flow__edge-path")!;
      expect(path.style.strokeDasharray).not.toBe("");
      expect(getByTestId("edge-broken-label-e-2").textContent).toContain("draft · port absent");
      fireEvent.click(getByTestId("edge-broken-delete-e-2"));
      expect(deleteEdge).toHaveBeenCalledWith(2);
    } finally {
      useEditStore.setState({ deleteEdge: original });
    }
  });

  it("an intact edge has no broken label", () => {
    const { queryByTestId } = render(<OrthogonalEdge {...edgeProps(0)} />, { wrapper: Wrapper });
    expect(queryByTestId("edge-broken-label-e-0")).toBeNull();
  });
});

describe("OrthogonalEdge on a Run", () => {
  it("marks the line and the pill with what the latest lap did", () => {
    const { container, getByTestId } = render(<OrthogonalEdge {...edgeProps(0, { label: "verdict = PASS", branch: "not_taken" })} />, {
      wrapper: Wrapper,
    });
    expect(container.querySelector(".cv-edge")).toHaveAttribute("data-branch", "not_taken");
    expect(getByTestId("edge-condition-label-e-0")).toHaveAttribute("data-branch", "not_taken");
    expect(getByTestId("edge-condition-label-e-0")).toHaveTextContent(/^verdict = PASS$/);
  });

  it("adds « forced » to the condition, or alone on an edge without one", () => {
    const { getByTestId } = render(
      <>
        <OrthogonalEdge {...edgeProps(0, { label: "verdict = PASS", branch: "taken", forced: true })} />
        <OrthogonalEdge {...edgeProps(1, { branch: "taken", forced: true })} />
      </>,
      { wrapper: Wrapper },
    );
    expect(getByTestId("edge-condition-label-e-0")).toHaveTextContent("verdict = PASS · forced");
    expect(getByTestId("edge-condition-label-e-1")).toHaveTextContent(/^forced$/);
  });
});
