import { fireEvent, render, screen } from "@testing-library/react";
import { Play } from "lucide-react";
import { describe, expect, it, vi } from "vitest";
import LeftPaneBar from "./LeftPaneBar";
import { LeftTabsProvider } from "./leftTabs";

const tabs = [{ id: "runs", label: "Runs", icon: Play, selected: 0 }];

describe("LeftPaneBar, the collapse of the left panel (CORE-481)", () => {
  it("ends with the button that collapses the panel, inside the left panel only", () => {
    const onCollapse = vi.fn();
    const { unmount } = render(
      <LeftTabsProvider value={{ tabs, active: "runs", onChange: () => {}, onCollapse }}>
        <LeftPaneBar title="Runs">
          <button type="button">New run</button>
        </LeftPaneBar>
      </LeftTabsProvider>,
    );
    const collapse = screen.getByRole("button", { name: "Collapse the Runs list" });
    expect(collapse.parentElement?.lastElementChild).toBe(collapse);
    fireEvent.click(collapse);
    expect(onCollapse).toHaveBeenCalledTimes(1);
    unmount();

    render(<LeftPaneBar title="Runs" />);
    expect(screen.queryByRole("button", { name: "Collapse the Runs list" })).toBeNull();
  });
});
