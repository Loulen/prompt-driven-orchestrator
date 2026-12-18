import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ManagerTab } from "./ManagerTab";

vi.mock("../../session/components/TmuxTerminal", () => ({
  default: ({ session, title }: { session: string; title?: string }) => (
    <div data-testid="tmux-terminal" data-session={session} data-title={title} />
  ),
}));
vi.mock("../../run/api/manager", () => ({ startRunManager: vi.fn(), stopRunManager: vi.fn() }));
vi.mock("../../run/store/gestureRightsStore", () => ({ useWhyNotOnRun: () => () => undefined }));

const runOf = (name: string | null) =>
  ({ run_id: "r1", name, status: "running", has_manager: true }) as never;

describe("ManagerTab: the terminal's identity", () => {
  it("names the Run before « Manager », the session name only on its chip", () => {
    render(<ManagerTab run={runOf("US 5")} session="pdo-mgr-r1" />);
    expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-title", "US 5 › Manager");
    expect(screen.queryByText("pdo-mgr-r1")).not.toBeInTheDocument();
  });

  it("says « Manager » alone when the Run has no name", () => {
    render(<ManagerTab run={runOf(null)} session="pdo-mgr-r1" />);
    expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-title", "Manager");
  });
});
