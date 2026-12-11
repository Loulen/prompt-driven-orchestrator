// CORE-541 — the edge panel edits an `any:` condition without losing it.
import { render, screen, fireEvent, within } from "@testing-library/react";
import { describe, it, expect, beforeEach } from "vitest";
import EdgeDetailPanel from "./EdgeDetailPanel";
import { useEditStore } from "../store/editStore";
import { formatWhenPill } from "./editEdgeDerivation";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EditorPipelineDef } from "../model/pipeline";
import { pickOption } from "../../test/kitSelect";

function makePipeline(edges: EdgeDef[]): EditorPipelineDef {
  return {
    name: "any-test",
    version: "1.0",
    variables: {},
    nodes: [
      {
        id: "reviewer",
        name: "reviewer",
        type: "agent",
        inputs: [{ name: "task" }],
        outputs: [
          {
            name: "verdict",
            frontmatter: {
              Verdict: { type: "enum", allowed: ["Pass", "Fail"] },
              Decision: { type: "enum", allowed: ["Shipped", "Held"] },
            },
          },
        ],
        interactive: false,
        view: { x: 0, y: 0 },
      },
      { id: "impl", name: "implementer", type: "agent", inputs: [{ name: "review" }], outputs: [{ name: "diff" }], interactive: false, view: { x: 200, y: 0 } },
    ],
    edges,
  };
}

const baseEdge: EdgeDef = {
  source: { node: "reviewer", port: "verdict" },
  target: { node: "impl", port: "review" },
};

function seed(when: EdgeDef["when"]) {
  useEditStore.setState({
    openTabs: [
      {
        id: "tab1",
        scope: "repo",
        pipeline: makePipeline([{ ...baseEdge, when }]),
        prompts: {},
        diagnostics: [],
        dirty: false,
        externalDirty: false,
      },
    ],
    activeTabId: "tab1",
    selection: { kind: "edge", id: null, edgeIndex: 0 },
  });
}

const when = () => useEditStore.getState().openTabs[0].pipeline.edges[0].when;
const ANY = { any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] };

beforeEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null } });
});

describe("EdgeDetailPanel — « Any of » (CORE-541)", () => {
  it("shows an `any:` condition as a group of its clauses, not « Always »", () => {
    seed(ANY);
    render(<EdgeDetailPanel />);
    const group = screen.getByTestId("any-group");
    expect(group).toHaveTextContent("Any of");
    expect(within(group).getAllByTestId("condition-row")).toHaveLength(2);
    expect(screen.queryByText("Always")).toBeNull();
  });

  it("adds an AND row and keeps the group intact", () => {
    seed(ANY);
    render(<EdgeDetailPanel />);
    fireEvent.click(screen.getByTestId("add-condition"));
    const andRow = screen.getAllByTestId("condition-row").find((r) => !screen.getByTestId("any-group").contains(r))!;
    pickOption(within(andRow).getByTestId("field-dropdown"), "Decision");
    pickOption(within(andRow).getByTestId("value-dropdown"), "Shipped");
    expect(when()).toEqual({ ...ANY, Decision: { eq: "Shipped" } });
  });

  it("edits one clause of the group and only that one; the pill follows", () => {
    seed({ Verdict: { eq: "Fail" }, ...ANY });
    render(<EdgeDetailPanel />);
    const second = within(screen.getByTestId("any-group")).getAllByTestId("condition-row")[1];
    fireEvent.change(within(second).getByTestId("value-input"), { target: { value: "3" } });
    expect(when()).toEqual({ Verdict: { eq: "Fail" }, any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 3 } }] });
    expect(formatWhenPill(when())).toBe("Verdict = Fail and (Verdict = Pass or iter ≥ 3)");
  });

  it("creates a group of two clauses from scratch", () => {
    seed(undefined);
    render(<EdgeDetailPanel />);
    fireEvent.click(screen.getByTestId("add-any-group"));
    fireEvent.click(screen.getByTestId("add-any-member"));
    const [a, b] = within(screen.getByTestId("any-group")).getAllByTestId("condition-row");
    pickOption(within(a).getByTestId("field-dropdown"), "Verdict");
    pickOption(within(a).getByTestId("value-dropdown"), "Pass");
    pickOption(within(b).getByTestId("field-dropdown"), "iter");
    pickOption(within(b).getByTestId("op-dropdown"), "≥");
    fireEvent.change(within(b).getByTestId("value-input"), { target: { value: "5" } });
    expect(when()).toEqual(ANY);
    expect(formatWhenPill(when())).toBe("Verdict = Pass or iter ≥ 5");
    // One group per clause: the grammar's `any` is a single key.
    expect(screen.queryByTestId("add-any-group")).toBeNull();
  });

  it("deletes the group and keeps the AND rows", () => {
    seed({ Decision: { eq: "Shipped" }, ...ANY });
    render(<EdgeDetailPanel />);
    fireEvent.click(screen.getByTestId("delete-any-group"));
    expect(when()).toEqual({ Decision: { eq: "Shipped" } });
  });

  it("removes the group with its last clause, never leaving an `any: []` that never fires", () => {
    seed({ any: [{ iter: { gte: 5 } }] });
    render(<EdgeDetailPanel />);
    fireEvent.click(within(screen.getByTestId("any-group")).getByTestId("delete-condition"));
    expect(when() ?? null).toBeNull();
  });

  it("keeps what it cannot edit as written when a row changes", () => {
    const kept = { x: { between: [1, 2] }, any: [{ a: { eq: 1 }, b: { eq: 2 } }, { iter: { gte: 5 } }] };
    seed(kept);
    render(<EdgeDetailPanel />);
    expect(screen.getAllByTestId("kept-condition")).toHaveLength(2);
    fireEvent.change(within(screen.getByTestId("any-group")).getByTestId("value-input"), { target: { value: "7" } });
    expect(when()).toEqual({ x: { between: [1, 2] }, any: [{ a: { eq: 1 }, b: { eq: 2 } }, { iter: { gte: 7 } }] });
  });

  it("offers no row on a key kept as a scalar", () => {
    seed({ Verdict: "Pass" } as unknown as EdgeDef["when"]);
    render(<EdgeDetailPanel />);
    fireEvent.click(screen.getByTestId("add-condition"));
    const w = when() as Record<string, unknown>;
    expect(w.Verdict).toBe("Pass");
    expect(Object.keys(w)).toHaveLength(2);
  });

  it("offers no new group over an `any` kept as written", () => {
    seed({ any: { Verdict: { eq: "Pass" } } } as unknown as EdgeDef["when"]);
    render(<EdgeDetailPanel />);
    expect(screen.getByTestId("kept-condition")).toBeInTheDocument();
    expect(screen.queryByTestId("add-any-group")).toBeNull();
  });

  it("counts the group in the Conditions header", () => {
    seed({ Decision: { eq: "Shipped" }, ...ANY });
    render(<EdgeDetailPanel />);
    expect(screen.getByText("Conditions").parentElement).toHaveTextContent("2");
  });
});
