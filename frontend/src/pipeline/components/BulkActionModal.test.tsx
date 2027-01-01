import { StrictMode, useState } from "react";
import { beforeEach, describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import BulkActionModal from "./BulkActionModal";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../../test/modalFrame";

const items = (...ids: string[]) => ids.map((id) => ({ id, label: id.toUpperCase() }));

describe("BulkActionModal", () => {
  it("confirms, runs every item, deselects the succeeded and auto-closes on full success", async () => {
    const run = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();
    const onSettled = vi.fn();
    render(
      <BulkActionModal
        destructive
        runningLabel="Cleaning up"
        title="Cleanup 2 runs?"
        description="removes worktrees"
        confirmLabel="Cleanup"
        items={items("a", "b")}
        run={run}
        onClose={onClose}
        onSettled={onSettled}
      />,
    );
    expect(screen.getByText("Cleanup 2 runs?")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(run).toHaveBeenCalledTimes(2);
    const outcome = onSettled.mock.calls[0][0];
    expect(outcome.succeeded.map((r: { id: string }) => r.id)).toEqual(["a", "b"]);
  });

  it("cancels without running anything", () => {
    const run = vi.fn();
    const onClose = vi.fn();
    render(
      <BulkActionModal
        destructive
        runningLabel="Deleting"
        title="Delete 1 trigger?"
        description="gone"
        confirmLabel="Delete"
        items={items("a")}
        run={run}
        onClose={onClose}
        onSettled={() => {}}
      />,
    );
    fireEvent.click(screen.getByTestId("bulk-cancel"));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(run).not.toHaveBeenCalled();
  });

  it("stops on a result screen listing failures on a partial failure", async () => {
    const run = vi.fn(async (id: string) => {
      if (id === "b") throw new Error("worktree busy");
    });
    const onClose = vi.fn();
    const onSettled = vi.fn();
    render(
      <BulkActionModal
        destructive
        runningLabel="Cleaning up"
        title="Cleanup 2 runs?"
        description="removes worktrees"
        confirmLabel="Cleanup"
        items={items("a", "b")}
        run={run}
        onClose={onClose}
        onSettled={onSettled}
      />,
    );
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    const failures = await screen.findByTestId("bulk-failures");
    expect(failures).toHaveTextContent("worktree busy");
    expect(screen.getByText("1 done, 1 failed")).toBeInTheDocument();
    // succeeded were deselected, but the modal stays open on failure
    expect(onSettled).toHaveBeenCalledTimes(1);
    expect(onSettled.mock.calls[0][0].succeeded.map((r: { id: string }) => r.id)).toEqual(["a"]);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("bulk-result-close"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("skips the confirm step and runs immediately for a reversible action", async () => {
    const run = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();
    render(
      <BulkActionModal
        skipConfirm
        runningLabel="Pausing"
        title=""
        description=""
        confirmLabel="Pause"
        items={items("a")}
        run={run}
        onClose={onClose}
        onSettled={() => {}}
      />,
    );
    expect(screen.queryByTestId("bulk-confirm")).not.toBeInTheDocument();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(run).toHaveBeenCalledTimes(1);
  });

  // CORE-299: the parent rebuilds `items` from live state (archived Runs drop out
  // of the cleanup list), so the counter's total must stay fixed at the start.
  describe("progress total while the parent's list shrinks", () => {
    function deferredRun() {
      const pending = new Map<string, () => void>();
      const run = vi.fn(
        (id: string) => new Promise<void>((resolve) => pending.set(id, resolve)),
      );
      const resolve = async (id: string) => {
        await waitFor(() => expect(pending.has(id)).toBe(true));
        pending.get(id)!();
      };
      return { run, resolve };
    }

    const onSettled = vi.fn();
    beforeEach(() => onSettled.mockClear());

    function modal(
      list: ReturnType<typeof items>,
      run: (id: string) => Promise<void>,
      skipConfirm = false,
    ) {
      return (
        <BulkActionModal
          destructive={!skipConfirm}
          skipConfirm={skipConfirm}
          runningLabel="Cleaning up"
          title="Cleanup runs?"
          description="removes worktrees"
          confirmLabel="Cleanup"
          items={list}
          run={run}
          onClose={() => {}}
          onSettled={onSettled}
        />
      );
    }

    it("keeps the total fixed at the confirmed count", async () => {
      const { run, resolve } = deferredRun();
      const { rerender } = render(modal(items("a", "b", "c"), run));
      fireEvent.click(screen.getByTestId("bulk-confirm"));
      expect(screen.getByTestId("bulk-progress")).toHaveTextContent("Cleaning up… 0/3");

      await resolve("a");
      await waitFor(() => expect(screen.getByTestId("bulk-progress")).toHaveTextContent("1/3"));
      rerender(modal(items("b", "c"), run));
      expect(screen.getByTestId("bulk-progress")).toHaveTextContent("1/3");

      await resolve("b");
      await waitFor(() => expect(screen.getByTestId("bulk-progress")).toHaveTextContent("2/3"));
      rerender(modal(items("c"), run));
      expect(screen.getByTestId("bulk-progress")).toHaveTextContent("2/3");
      await resolve("c");
      await waitFor(() => expect(onSettled).toHaveBeenCalled());
    });

    it("keeps the total fixed on the skipConfirm path", async () => {
      const { run, resolve } = deferredRun();
      const { rerender } = render(modal(items("a", "b"), run, true));
      expect(screen.getByTestId("bulk-progress")).toHaveTextContent("0/2");

      await resolve("a");
      await waitFor(() => expect(screen.getByTestId("bulk-progress")).toHaveTextContent("1/2"));
      rerender(modal(items("b"), run, true));
      expect(screen.getByTestId("bulk-progress")).toHaveTextContent("1/2");
      await resolve("b");
      await waitFor(() => expect(onSettled).toHaveBeenCalled());
    });
  });
});

describe("the cadre de modale (CORE-419)", () => {
  forgetModalFrames();

  it("keeps its compact width, with the gestures", () => {
    render(
      <BulkActionModal
        runningLabel="Deleting"
        title="Delete 1 trigger?"
        description="gone"
        confirmLabel="Delete"
        items={items("a")}
        run={vi.fn()}
        onClose={vi.fn()}
        onSettled={vi.fn()}
      />,
    );
    const dialog = screen.getByRole("dialog", { name: "Delete 1 trigger?" });
    expectModalFrame(dialog, "s");
    expectRememberedAs(dialog, "bulk-action");
  });
});

describe("the keyboard", () => {
  const listKey = vi.fn();
  beforeEach(() => listKey.mockClear());

  /** A list with its keys, and the window one of its rows opens. */
  function Page({ run = vi.fn(), skipConfirm }: { run?: (id: string) => Promise<void>; skipConfirm?: boolean }) {
    const [open, setOpen] = useState(false);
    return (
      <>
        <div onKeyDown={(e) => listKey(e.key)}>
          <button onClick={() => setOpen(true)}>row</button>
        </div>
        {open && (
          <BulkActionModal
            skipConfirm={skipConfirm}
            runningLabel="Cleaning up"
            title="Cleanup 1 run?"
            description="removes worktrees"
            confirmLabel="Cleanup"
            items={items("a")}
            run={run}
            onClose={() => setOpen(false)}
            onSettled={() => {}}
          />
        )}
        <div role="dialog" aria-modal="true" aria-label="Command palette">
          <input aria-label="Search" />
        </div>
      </>
    );
  }
  const row = () => screen.getByText("row");
  const modal = () => screen.queryByTestId("bulk-action-modal");
  function open(page = <Page />) {
    render(page);
    row().focus();
    fireEvent.click(row());
  }

  it("comes in on Cancel at the opening, in a modal dialog", () => {
    open();
    expect(screen.getByTestId("bulk-cancel")).toHaveFocus();
    expect(modal()).toHaveAttribute("aria-modal", "true");
  });

  it("goes back to the opener on Cancel, React mounting it twice or not", () => {
    open(<StrictMode><Page /></StrictMode>);
    expect(screen.getByTestId("bulk-cancel")).toHaveFocus();
    fireEvent.click(screen.getByTestId("bulk-cancel"));
    expect(row()).toHaveFocus();
  });

  it("closes on Escape, which never reaches the list, even with the focus left there", () => {
    open();
    row().focus();
    fireEvent.keyDown(row(), { key: "Escape" });
    expect(modal()).toBeNull();
    expect(listKey).not.toHaveBeenCalled();
    expect(row()).toHaveFocus();
  });

  it("keeps Tab in the window, from its last control and from the list", () => {
    open();
    // jsdom lays nothing out: `keepTabInside` reads a control as shown by its offsetParent.
    for (const button of modal()!.querySelectorAll("button")) {
      Object.defineProperty(button, "offsetParent", { value: document.body });
    }
    const confirm = screen.getByTestId("bulk-confirm");
    confirm.focus();
    fireEvent.keyDown(confirm, { key: "Tab" });
    expect(modal()).toContainElement(document.activeElement as HTMLElement);
    expect(confirm).not.toHaveFocus();
    row().focus();
    fireEvent.keyDown(row(), { key: "Tab" });
    expect(modal()).toContainElement(document.activeElement as HTMLElement);
  });

  it("stays in the window from a phase to the next, Escape inert mid-run", async () => {
    let fail = () => {};
    open(<Page run={() => new Promise((_, reject) => (fail = () => reject(new Error("busy"))))} />);
    await userEvent.setup().click(screen.getByTestId("bulk-confirm"));
    expect(modal()).toHaveFocus();
    fireEvent.keyDown(modal()!, { key: "Escape" });
    expect(modal()).toBeInTheDocument();
    fail();
    expect(await screen.findByTestId("bulk-result-close")).toHaveFocus();
    fireEvent.click(screen.getByTestId("bulk-result-close"));
    expect(row()).toHaveFocus();
  });

  it("is held by the window of an action with no confirmation, then goes back", async () => {
    let done = () => {};
    open(<Page skipConfirm run={() => new Promise((resolve) => (done = resolve))} />);
    expect(modal()).toHaveFocus();
    done();
    await waitFor(() => expect(row()).toHaveFocus());
    expect(modal()).toBeNull();
  });

  it("is left to the palette opened over the window", async () => {
    let done = () => {};
    open(<Page run={() => new Promise((resolve) => (done = resolve))} />);
    const search = screen.getByLabelText("Search");
    search.focus();
    expect(fireEvent.keyDown(search, { key: "Tab" })).toBe(true);
    fireEvent.keyDown(search, { key: "Escape" });
    expect(modal()).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    done();
    await waitFor(() => expect(modal()).toBeNull());
    expect(search).toHaveFocus();
  });
});
