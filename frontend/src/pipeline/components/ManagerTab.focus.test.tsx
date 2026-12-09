import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ManagerTab } from "./ManagerTab";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../../session/model/terminalFocusIntent";

vi.mock("../../session/components/TmuxTerminal", () => ({ default: () => <div /> }));
vi.mock("../../run/api/manager", () => ({ startRunManager: vi.fn(async () => {}), stopRunManager: vi.fn() }));
vi.mock("../../run/store/gestureRightsStore", () => ({ useWhyNotOnRun: () => () => undefined }));

const run = { run_id: "r1", status: "running", has_manager: false } as never;

describe("ManagerTab: Start manager (CORE-494)", () => {
  beforeEach(() => resetTerminalFocusIntent());

  it("a mouse click on Start arms the terminal focus", () => {
    render(<ManagerTab run={run} session="pdo-mgr-r1" />);
    fireEvent.click(screen.getByTestId("manager-start"), { detail: 1 });
    expect(consumeTerminalFocus()).toBe(true);
  });

  it("a keyboard activation does not", () => {
    render(<ManagerTab run={run} session="pdo-mgr-r1" />);
    fireEvent.click(screen.getByTestId("manager-start"), { detail: 0 });
    expect(consumeTerminalFocus()).toBe(false);
  });
});
