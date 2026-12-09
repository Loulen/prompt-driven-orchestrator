import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import SessionViewSwitch from "./SessionViewSwitch";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../../../../session/model/terminalFocusIntent";

describe("SessionViewSwitch: terminal focus intent (CORE-494)", () => {
  beforeEach(() => resetTerminalFocusIntent());

  it("a mouse click on the Terminal tab arms the terminal focus", () => {
    const onChange = vi.fn();
    render(<SessionViewSwitch mode="conversation" onChange={onChange} refusal={null} />);
    fireEvent.click(screen.getByTestId("session-tab-terminal"), { detail: 1 });
    expect(onChange).toHaveBeenCalledWith("terminal");
    expect(consumeTerminalFocus()).toBe(true);
  });

  it("Enter / Space on the Terminal tab (detail 0) does not", () => {
    render(<SessionViewSwitch mode="conversation" onChange={() => {}} refusal={null} />);
    fireEvent.click(screen.getByTestId("session-tab-terminal"), { detail: 0 });
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("ArrowLeft to the Terminal tab does not", () => {
    const onChange = vi.fn();
    render(<SessionViewSwitch mode="conversation" onChange={onChange} refusal={null} />);
    fireEvent.keyDown(screen.getByTestId("session-tab-conversation"), { key: "ArrowLeft" });
    expect(onChange).toHaveBeenCalledWith("terminal");
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("a mouse click on the Conversation tab does not", () => {
    render(<SessionViewSwitch mode="terminal" onChange={() => {}} refusal={null} />);
    fireEvent.click(screen.getByTestId("session-tab-conversation"), { detail: 1 });
    expect(consumeTerminalFocus()).toBe(false);
  });
});
