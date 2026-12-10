/**
 * CORE-481: the side panels of the Mode Canvas collapse to a rail: the Runs
 * list (one state with the Mode Chat) and the node's detail panel, by their
 * header's button, their rail, or `[` and `]`, kept on the device.
 */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { resetPanelCollapse } from "../hooks/usePanelCollapse";
import { PANEL_COLLAPSE_KEYS } from "../lib/panelCollapse";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import InspectorTabs from "../pipeline/components/InspectorTabs";
import { useWorkbenchPanels } from "./useWorkbenchPanels";

const runs = [
  { run_id: "a", status: "running" },
  { run_id: "b", status: "running" },
  { run_id: "c", status: "completed" },
] as RunListEntry[];

function Workbench({ routerCollapsed = false, keysOn = true }: { routerCollapsed?: boolean; keysOn?: boolean }) {
  const panels = useWorkbenchPanels({ routerCollapsed, keysOn, runs, detailLabel: "planner" });
  return (
    <div>
      {panels.leftRail}
      <div data-testid="left" data-collapsed={panels.leftCollapsed || undefined}>
        <button type="button" onClick={panels.collapseRuns}>
          collapse runs
        </button>
      </div>
      <div data-testid="right" data-collapsed={panels.rightCollapsed || undefined}>
        <InspectorTabs activeTab="run" onTabChange={() => {}}>
          <span data-testid="node-detail">detail</span>
        </InspectorTabs>
      </div>
      {panels.rightRail}
    </div>
  );
}

const collapsed = (id: string) => screen.getByTestId(id).hasAttribute("data-collapsed");

afterEach(() => {
  localStorage.clear();
  act(() => resetPanelCollapse());
});

describe("useWorkbenchPanels", () => {
  it("collapses the Runs list to a rail that keeps the running Runs in sight", () => {
    render(<Workbench />);
    expect(screen.queryByTestId("runs-rail")).toBeNull();
    fireEvent.click(screen.getByText("collapse runs"));
    expect(collapsed("left")).toBe(true);
    expect(screen.getByTestId("runs-rail")).toHaveTextContent("Runs");
    expect(screen.getByTestId("runs-rail-running").querySelector('[role="img"]')).toHaveAccessibleName(
      "2 Runs running",
    );
    expect(localStorage.getItem(PANEL_COLLAPSE_KEYS.runs)).toBe("1");
    fireEvent.click(screen.getByRole("button", { name: "Expand the Runs list" }));
    expect(collapsed("left")).toBe(false);
  });

  it("collapses the node panel from its bar and reopens it from its rail, the node still shown", () => {
    render(<Workbench />);
    fireEvent.click(screen.getByRole("button", { name: "Collapse the node panel" }));
    expect(collapsed("right")).toBe(true);
    expect(screen.getByTestId("detail-rail")).toHaveTextContent("planner");
    fireEvent.click(screen.getByTestId("detail-rail-expand"));
    expect(collapsed("right")).toBe(false);
    expect(screen.getByTestId("node-detail")).toBeInTheDocument();
  });

  it("toggles with `[` and `]`, only while the Workbench is in front", () => {
    const { rerender } = render(<Workbench />);
    fireEvent.keyDown(window, { key: "[" });
    fireEvent.keyDown(window, { key: "]" });
    expect(collapsed("left")).toBe(true);
    expect(collapsed("right")).toBe(true);
    rerender(<Workbench keysOn={false} />);
    fireEvent.keyDown(window, { key: "[" });
    expect(collapsed("left")).toBe(true);
  });

  it("leaves no rail where the pane has nothing to show", () => {
    localStorage.setItem(PANEL_COLLAPSE_KEYS.detail, "1");
    render(<Workbench routerCollapsed />);
    expect(collapsed("right")).toBe(true);
    expect(screen.queryByTestId("detail-rail")).toBeNull();
    fireEvent.keyDown(window, { key: "]" });
    expect(localStorage.getItem(PANEL_COLLAPSE_KEYS.detail)).toBe("1");
  });

  it("collapses nothing on a phone-width screen, and keeps the state for a wide one", () => {
    localStorage.setItem(PANEL_COLLAPSE_KEYS.runs, "1");
    const width = window.innerWidth;
    try {
      Object.defineProperty(window, "innerWidth", { value: 390, configurable: true });
      render(<Workbench />);
      expect(collapsed("left")).toBe(false);
      expect(screen.queryByTestId("runs-rail")).toBeNull();
      fireEvent.keyDown(window, { key: "[" });
      expect(localStorage.getItem(PANEL_COLLAPSE_KEYS.runs)).toBe("1");
      Object.defineProperty(window, "innerWidth", { value: 1440, configurable: true });
      act(() => window.dispatchEvent(new Event("resize")));
      expect(collapsed("left")).toBe(true);
    } finally {
      Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
    }
  });
});
