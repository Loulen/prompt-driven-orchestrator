import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Bot, Info } from "lucide-react";
import InfoTabs from "./InfoTabs";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../../session/model/terminalFocusIntent";

const items = [
  { key: "info", label: "Info", icon: Info },
  { key: "manager", label: "Manager", icon: Bot },
];

describe("InfoTabs: terminal focus intent (CORE-494)", () => {
  beforeEach(() => resetTerminalFocusIntent());

  it("a mouse click on a tab arms the terminal focus", () => {
    render(<InfoTabs items={items} value="info" onChange={() => {}} />);
    fireEvent.click(screen.getByTestId("info-tab-manager"), { detail: 1 });
    expect(consumeTerminalFocus()).toBe(true);
  });

  it("Enter / Space (detail 0) does not", () => {
    render(<InfoTabs items={items} value="info" onChange={() => {}} />);
    fireEvent.click(screen.getByTestId("info-tab-manager"), { detail: 0 });
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("ArrowRight moves to the tab and arms nothing", () => {
    render(<InfoTabs items={items} value="info" onChange={() => {}} />);
    fireEvent.keyDown(screen.getByTestId("info-tab-info"), { key: "ArrowRight" });
    expect(consumeTerminalFocus()).toBe(false);
  });

  describe("a tab picked from the « More tabs » menu", () => {
    // A strip too narrow for both tabs: the Manager goes to the menu.
    beforeEach(() => {
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(DOMRect.fromRect({ width: 100, height: 32 }));
      return () => vi.restoreAllMocks();
    });

    const openMenuAndPick = (detail: number) => {
      const onChange = vi.fn();
      render(<InfoTabs items={items} value="info" onChange={onChange} />);
      fireEvent.click(screen.getByTestId("info-tabs-more"));
      fireEvent.click(screen.getByRole("menuitem", { name: /Manager/ }), { detail });
      expect(onChange).toHaveBeenCalledWith("manager");
    };

    it("with the mouse arms the terminal focus", () => {
      openMenuAndPick(1);
      expect(consumeTerminalFocus()).toBe(true);
    });

    it("with Enter / Space (detail 0) does not", () => {
      openMenuAndPick(0);
      expect(consumeTerminalFocus()).toBe(false);
    });
  });
});
