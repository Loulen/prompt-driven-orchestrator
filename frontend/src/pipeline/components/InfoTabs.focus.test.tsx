import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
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
});
