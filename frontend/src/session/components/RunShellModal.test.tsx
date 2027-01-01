import { StrictMode, useEffect, useRef, useState } from "react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, fireEvent, waitFor } from "@testing-library/react";
import RunShellModal from "./RunShellModal";
import RowMenu, { RowMenuItem } from "../../shared/ui/RowMenu";
import { clickBackdrop } from "../../test/clickBackdrop";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../model/terminalFocusIntent";

/** Whether the mocked terminal waits for `openTerminal()`, as one whose code is still loading. */
const late = vi.hoisted(() => ({ on: false, open: () => {} }));
const openTerminal = () => act(() => late.open());

// Mock the inline terminal so the test never spins up xterm.js / a real PTY
// WebSocket in jsdom. It echoes back the `session` prop it received so the test
// can assert the modal wires the right session through (#316), and takes the
// focus as the real one does (`useXtermSession`): at its opening, if asked to.
vi.mock("./TmuxTerminal", () => ({
  default: function MockTerminal({ session, title, expanded }: { session: string; title?: string; expanded?: boolean }) {
    const input = useRef<HTMLTextAreaElement>(null);
    const [open, setOpen] = useState(!late.on);
    useEffect(() => {
      late.open = () => setOpen(true);
      if (open && consumeTerminalFocus()) input.current?.focus();
    }, [open]);
    return (
      <div data-testid="tmux-terminal" data-session={session} data-title={title} data-expanded={String(!!expanded)}>
        {open && <textarea ref={input} className="xterm-helper-textarea" data-testid="shell-input" />}
      </div>
    );
  },
}));

/** The page: the button that opens the shell, and another one behind the window. */
function Page() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Open shell in worktree</button>
      <button>Fit view</button>
      {open && <RunShellModal place="machine" session="pdo-shell-x" onClose={() => setOpen(false)} />}
    </>
  );
}

/** A Run's row: its menu opens the shell once the daemon answered. */
function Row() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <RowMenu label="More actions" testId="menu">
        <RowMenuItem onClick={() => void Promise.resolve().then(() => setOpen(true))}>Open shell</RowMenuItem>
      </RowMenu>
      {open && <RunShellModal place="machine" session="pdo-shell-x" onClose={() => setOpen(false)} />}
    </>
  );
}

function openFromThePage(page = <Page />) {
  render(page);
  const opener = screen.getByText("Open shell in worktree");
  opener.focus();
  fireEvent.click(opener);
  return opener;
}

describe("RunShellModal", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    late.on = false;
    resetTerminalFocusIntent();
  });

  it("mounts the inline terminal with the shell session name", () => {
    render(<RunShellModal place="machine" session="pdo-shell-20260704-100029-abc1234" onClose={vi.fn()} />);
    expect(screen.getByTestId("run-shell-modal")).toBeInTheDocument();
    const term = screen.getByTestId("tmux-terminal");
    expect(term.getAttribute("data-session")).toBe("pdo-shell-20260704-100029-abc1234");
    // Rendered expanded (full-modal), per the plan.
    expect(term.getAttribute("data-expanded")).toBe("true");
  });

  it("gives the focus back to the button of the row's menu that opened it", async () => {
    render(<Row />);
    fireEvent.click(screen.getByTestId("menu"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Open shell" }));
    await waitFor(() => expect(screen.getByTestId("shell-input")).toHaveFocus());
    await waitFor(() => expect(screen.queryByTestId("menu-content")).toBeNull());
    fireEvent.click(screen.getByTestId("run-shell-close"));
    expect(screen.getByTestId("menu")).toHaveFocus();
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

  it("is exposed as a modal dialog named « Run shell », around the terminal", () => {
    render(<RunShellModal place="machine" session="pdo-shell-x" runName="US 5" onClose={vi.fn()} />);
    const dialog = screen.getByRole("dialog", { name: "Run shell" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(dialog).toContainElement(screen.getByTestId("tmux-terminal"));
  });

  it("opens with the keyboard in the shell, and gives it back to the opener when closed", () => {
    const opener = openFromThePage();
    expect(screen.getByTestId("shell-input")).toHaveFocus();
    fireEvent.click(screen.getByTestId("run-shell-close"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("keeps the opener and the shell's focus when React mounts it twice", () => {
    const opener = openFromThePage(<StrictMode><Page /></StrictMode>);
    expect(screen.getByTestId("shell-input")).toHaveFocus();
    fireEvent.click(screen.getByTestId("run-shell-close"));
    expect(opener).toHaveFocus();
  });

  it("holds the focus itself until the terminal opens, then hands it over", () => {
    late.on = true;
    openFromThePage();
    expect(screen.getByRole("dialog", { name: "Run shell" })).toHaveFocus();
    openTerminal();
    expect(screen.getByTestId("shell-input")).toHaveFocus();
  });

  it("a terminal that opens late leaves the focus the user moved to Close", () => {
    late.on = true;
    openFromThePage();
    screen.getByTestId("run-shell-close").focus();
    openTerminal();
    expect(screen.getByTestId("run-shell-close")).toHaveFocus();
  });

  it("closed before its terminal opened, leaves no focus for the next terminal of the page", () => {
    late.on = true;
    openFromThePage();
    fireEvent.click(screen.getByTestId("run-shell-close"));
    expect(consumeTerminalFocus()).toBe(false);
  });

  it("keeps Tab in the window, from its last control and from a focus left on the page", () => {
    late.on = true;
    openFromThePage();
    const close = screen.getByTestId("run-shell-close");
    // jsdom lays nothing out: `keepTabInside` reads a control as shown by its offsetParent.
    Object.defineProperty(close, "offsetParent", { value: document.body });
    close.focus();
    expect(fireEvent.keyDown(close, { key: "Tab" })).toBe(false);
    expect(close).toHaveFocus();
    const behind = screen.getByText("Fit view");
    behind.focus();
    expect(fireEvent.keyDown(behind, { key: "Tab" })).toBe(false);
    expect(close).toHaveFocus();
  });

  it("leaves Tab to the shell when the terminal has the focus (completion)", () => {
    openFromThePage();
    const input = screen.getByTestId("shell-input");
    expect(fireEvent.keyDown(input, { key: "Tab" })).toBe(true);
    expect(fireEvent.keyDown(input, { key: "Tab", shiftKey: true })).toBe(true);
    expect(input).toHaveFocus();
  });

  it("closes on Escape when focus is outside the terminal", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    screen.getByTestId("run-shell-close").focus();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does NOT steal Escape from a focused terminal (vim/less/readline)", () => {
    const onClose = vi.fn();
    render(<RunShellModal place="machine" session="pdo-shell-x" onClose={onClose} />);
    const input = screen.getByTestId("shell-input");
    input.focus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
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
