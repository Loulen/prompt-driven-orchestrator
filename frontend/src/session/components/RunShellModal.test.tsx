import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import RunShellModal from "./RunShellModal";
import { clickBackdrop } from "../../test/clickBackdrop";

// Mock the inline terminal so the test never spins up xterm.js / a real PTY
// WebSocket in jsdom. It echoes back the `session` prop it received so the test
// can assert the modal wires the right session through (#316).
vi.mock("./TmuxTerminal", () => ({
  default: ({ session, title, expanded }: { session: string; title?: string; expanded?: boolean }) => (
    <div data-testid="tmux-terminal" data-session={session} data-title={title} data-expanded={String(!!expanded)} />
  ),
}));

describe("RunShellModal", () => {
  beforeEach(() => vi.clearAllMocks());

  it("mounts the inline terminal with the shell session name", () => {
    render(<RunShellModal place="machine" session="pdo-shell-20260704-100029-abc1234" onClose={vi.fn()} />);
    expect(screen.getByTestId("run-shell-modal")).toBeInTheDocument();
    const term = screen.getByTestId("tmux-terminal");
    expect(term.getAttribute("data-session")).toBe("pdo-shell-20260704-100029-abc1234");
    // Rendered expanded (full-modal), per the plan.
    expect(term.getAttribute("data-expanded")).toBe("true");
  });

  // « Identité du terminal »: the shell says whose worktree it is in.
  it("names the Run in the header and the terminal title, not the session", () => {
    render(<RunShellModal place="machine" session="pdo-shell-x" runName="US 5" onClose={vi.fn()} />);
    expect(screen.getByTestId("run-shell-run-name")).toHaveTextContent("US 5");
    expect(screen.queryByText("pdo-shell-x")).not.toBeInTheDocument();
    expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-title", "US 5 › Shell");
  });

  it("says « Shell » alone for a Run with no name", () => {
    render(<RunShellModal place="machine" session="pdo-shell-x" runName={null} onClose={vi.fn()} />);
    expect(screen.queryByTestId("run-shell-run-name")).not.toBeInTheDocument();
    expect(screen.getByTestId("tmux-terminal")).toHaveAttribute("data-title", "Shell");
  });

  it("says where the shell runs", () => {
    const { rerender } = render(<RunShellModal session="pdo-shell-x" place="container" onClose={vi.fn()} />);
    expect(screen.getByTestId("run-shell-place")).toHaveTextContent("In the Run's container");
    rerender(<RunShellModal session="pdo-shell-x" place="machine" onClose={vi.fn()} />);
    expect(screen.getByTestId("run-shell-place")).toHaveTextContent("On the machine");
  });

  it("closes on Escape when focus is outside the terminal", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does NOT steal Escape from a focused terminal (vim/less/readline)", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    // Simulate xterm's focusable helper textarea being the active element.
    const ta = document.createElement("textarea");
    ta.className = "xterm-helper-textarea";
    document.body.appendChild(ta);
    ta.focus();
    fireEvent.keyDown(ta, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    ta.remove();
  });

  it("closes on the close button", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    fireEvent.click(screen.getByTestId("run-shell-close"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes when the backdrop is clicked, not when the card is clicked", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    // Clicking the card (terminal) must NOT close.
    fireEvent.click(screen.getByTestId("tmux-terminal"));
    expect(onClose).not.toHaveBeenCalled();
    // A press on the card released over the backdrop must NOT close.
    const backdrop = screen.getByTestId("run-shell-modal");
    fireEvent.pointerDown(screen.getByTestId("tmux-terminal"));
    fireEvent.pointerUp(backdrop);
    fireEvent.click(backdrop);
    expect(onClose).not.toHaveBeenCalled();
    // Pressing and releasing on the backdrop itself closes.
    clickBackdrop(backdrop);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
