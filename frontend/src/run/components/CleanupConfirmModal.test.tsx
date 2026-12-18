import { beforeEach, describe, it, expect, vi } from "vitest";
import { act, render, screen, fireEvent, within } from "@testing-library/react";
import CleanupConfirmModal from "./CleanupConfirmModal";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { checkArchive } from "../api/commands";

vi.mock("../api/commands", () => ({ checkArchive: vi.fn() }));
const mockCheck = vi.mocked(checkArchive);

beforeEach(() => {
  mockCheck.mockReset();
  mockCheck.mockResolvedValue({ retained: true, losses: [] });
});

/** The dry run answered: the Archive button no longer waits. */
const checked = () => screen.findByTestId("cleanup-retained");

const archived = () => vi.fn(() => Promise.resolve());

// A realistic run id: `slice(-7)` === "abc1234".
const RUN_ID = "20260622-091516-abc1234";
const SHORT_ID = "abc1234";

describe("CleanupConfirmModal", () => {
  describe("live run (gated)", () => {
    it("says the run has not completed, kills its sessions, and shows the short id to type", () => {
      render(
        <CleanupConfirmModal
          runId={RUN_ID}
          isLive
          onConfirm={archived()}
          onCancel={vi.fn()}
        />,
      );
      const dialog = screen.getByRole("dialog", { name: "Archive this run before it completes?" });
      expect(dialog).toHaveTextContent("Kills its active sessions");
      expect(within(dialog).getByText(RUN_ID)).toHaveClass("d-confirm__target");
      // The expected short id is shown inline so the friction is derivable on screen.
      expect(within(dialog).getByText(SHORT_ID)).toBeInTheDocument();
      // #315/ADR-0020: the copy must NOT claim completed outputs are lost — they
      // are preserved and stay viewable read-only after archiving.
      expect(screen.queryByText(/outputs are lost/i)).toBeNull();
      // The typed confirmation takes the focus.
      expect(screen.getByTestId("cleanup-confirm-input")).toHaveFocus();
    });

    it("disables the confirm button on mount and a stray click does not archive", () => {
      const onConfirm = archived();
      render(
        <CleanupConfirmModal
          runId={RUN_ID}
          isLive
          onConfirm={onConfirm}
          onCancel={vi.fn()}
        />,
      );
      const button = screen.getByTestId("cleanup-confirm-button");
      expect(button).toBeDisabled();
      fireEvent.click(button);
      expect(onConfirm).not.toHaveBeenCalled();
    });

    it("keeps the button disabled for the wrong text, enables it for the short id", async () => {
      const onConfirm = archived();
      render(
        <CleanupConfirmModal
          runId={RUN_ID}
          isLive
          onConfirm={onConfirm}
          onCancel={vi.fn()}
        />,
      );
      await checked();
      const input = screen.getByTestId("cleanup-confirm-input");
      const button = screen.getByTestId("cleanup-confirm-button");

      fireEvent.change(input, { target: { value: "wrong" } });
      expect(button).toBeDisabled();
      fireEvent.click(button);
      expect(onConfirm).not.toHaveBeenCalled();

      fireEvent.change(input, { target: { value: SHORT_ID } });
      expect(button).toBeEnabled();
      fireEvent.click(button);
      expect(onConfirm).toHaveBeenCalledTimes(1);
    });

    it("submits on Enter only once the short id is typed", async () => {
      const onConfirm = archived();
      render(
        <CleanupConfirmModal
          runId={RUN_ID}
          isLive
          onConfirm={onConfirm}
          onCancel={vi.fn()}
        />,
      );
      await checked();
      const input = screen.getByTestId("cleanup-confirm-input");

      fireEvent.keyDown(input, { key: "Enter" });
      expect(onConfirm).not.toHaveBeenCalled();

      fireEvent.change(input, { target: { value: SHORT_ID } });
      fireEvent.keyDown(input, { key: "Enter" });
      expect(onConfirm).toHaveBeenCalledTimes(1);
    });
  });

  describe("terminal run (light)", () => {
    it("renders the light copy with no typed gate and confirms on a single click", async () => {
      const onConfirm = archived();
      render(
        <CleanupConfirmModal
          runId={RUN_ID}
          onConfirm={onConfirm}
          onCancel={vi.fn()}
        />,
      );
      // #315/ADR-0020: the terminal-run copy states worktrees are removed but the
      // run's outputs are kept (viewable read-only) — never "lost".
      expect(screen.getByRole("dialog", { name: "Archive this run?" })).toHaveTextContent(
        "Removes its worktrees, keeps its outputs",
      );
      expect(screen.queryByText(/artifacts.*lost|outputs.*lost/i)).toBeNull();
      // No typed-confirmation input on the terminal branch.
      expect(screen.queryByTestId("cleanup-confirm-input")).toBeNull();

      await checked();
      const button = screen.getByTestId("cleanup-confirm-button");
      expect(button).toBeEnabled();
      fireEvent.click(button);
      expect(onConfirm).toHaveBeenCalledTimes(1);
      expect(onConfirm).toHaveBeenCalledWith(false);
    });
  });

  it("calls onCancel from the cancel button and never confirms on render", () => {
    const onConfirm = archived();
    const onCancel = vi.fn();
    render(
      <CleanupConfirmModal
        runId={RUN_ID}
        isLive
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );
    expect(onConfirm).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Cancel"));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("spells out the cascade (#815): finished children archived too, live ones refused", () => {
    render(
      <CleanupConfirmModal
        runId="run-abcdef1"
        onConfirm={archived()}
        onCancel={() => {}}
        cascade={{ finished: 2, live: 1 }}
      />,
    );
    expect(screen.getByTestId("cleanup-cascade")).toHaveTextContent(
      "2 finished child runs will be archived with it. 1 child run is still live: the daemon will refuse until it is stopped.",
    );
  });

  it("says nothing about children when there are none", () => {
    render(
      <CleanupConfirmModal
        runId="run-abcdef1"
        onConfirm={archived()}
        onCancel={() => {}}
        cascade={{ finished: 0, live: 0 }}
      />,
    );
    expect(screen.queryByTestId("cleanup-cascade")).not.toBeInTheDocument();
  });

  describe("as the archive is sent (CORE-378)", () => {
    it("closes at once, the archive still running", async () => {
      const onConfirm = vi.fn(() => new Promise<void>(() => {}));
      const onCancel = vi.fn();
      render(<CleanupConfirmModal runId={RUN_ID} onConfirm={onConfirm} onCancel={onCancel} />);
      await checked();
      fireEvent.click(screen.getByTestId("cleanup-confirm-button"));
      expect(onConfirm).toHaveBeenCalledOnce();
      expect(onCancel).toHaveBeenCalledOnce();
    });

    it("toasts a refusal with the daemon's message instead of holding the dialog", async () => {
      resetToasts();
      const onConfirm = vi.fn(() => Promise.reject(new Error("1 child run is still live")));
      const onCancel = vi.fn();
      render(<CleanupConfirmModal runId={RUN_ID} onConfirm={onConfirm} onCancel={onCancel} />);
      await checked();
      await act(async () => fireEvent.click(screen.getByTestId("cleanup-confirm-button")));
      expect(onCancel).toHaveBeenCalledOnce();
      expect(useToasts.getState().toasts).toEqual([
        expect.objectContaining({ kind: "error", title: "Archiving failed", message: "1 child run is still live" }),
      ]);
    });
  });
});
