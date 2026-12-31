/**
 * The focus of the bulk dialog (CORE-772), over a list with one ticked row: it
 * enters on what destroys nothing, stays inside at each phase, and goes back to
 * the row, else to the list.
 */
import { useState } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import BulkActionModal, { type BulkRefusal } from "./BulkActionModal";
import StatusMark from "../../shared/ui/leftList/StatusMark";
import { Tooltip } from "../../shared/ui/kit";

// jsdom lays nothing out: every element counts as shown here.
beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "offsetParent", {
    configurable: true,
    get() {
      return this.parentNode;
    },
  });
});
afterAll(() => {
  delete (HTMLElement.prototype as { offsetParent?: unknown }).offsetParent;
});

const onPageKey = vi.fn();
const onSelect = vi.fn();

const refusal: BulkRefusal = {
  isRefused: () => true,
  doneWord: "archived",
  render: () => <Tooltip label="Why it is refused"><button type="button">why</button></Tooltip>,
  overrideLabel: "Archive anyway",
  overrideRunningLabel: "Archiving",
  override: async () => {},
};

function Page({ run, rows = true, withRefusal, skipConfirm }: { run: () => Promise<void>; rows?: boolean; withRefusal?: boolean; skipConfirm?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="lp-pane">
      <div className="lp-scroll" data-testid="list" tabIndex={-1} onKeyDown={(e) => e.key === "Delete" && setOpen(true)}>
        {rows && <StatusMark glyph={null} selected label="Select a" onSelect={onSelect} testId="row" />}
      </div>
      <button type="button">elsewhere</button>
      {open && (
        <BulkActionModal
          destructive
          skipConfirm={skipConfirm}
          runningLabel="Deleting"
          title="Delete 1 row?"
          description="gone"
          confirmLabel="Delete"
          items={[{ id: "a", label: "A" }]}
          run={run}
          refusal={withRefusal ? refusal : undefined}
          onClose={() => setOpen(false)}
          onSettled={() => {}}
        />
      )}
    </div>
  );
}

/** Opens the dialog with `Delete` from the ticked row; `end` settles its only item. */
function open(props: { withRefusal?: boolean; skipConfirm?: boolean } = {}) {
  let resolve!: () => void;
  let reject!: (e: Error) => void;
  const item = new Promise<void>((ok, ko) => ((resolve = ok), (reject = ko)));
  const run = vi.fn(() => item);
  const { rerender } = render(<Page run={run} {...props} />);
  act(() => screen.getByTestId("row").focus());
  fireEvent.keyDown(screen.getByTestId("row"), { key: "Delete" });
  const dropRow = () => rerender(<Page run={run} {...props} rows={false} />);
  return { run, dropRow, succeed: () => act(async () => resolve()), fail: () => act(async () => reject(new Error("busy"))) };
}

const dialog = () => screen.getByTestId("bulk-action-modal");

beforeEach(() => {
  onPageKey.mockReset();
  onSelect.mockReset();
  document.addEventListener("keydown", onPageKey);
  return () => document.removeEventListener("keydown", onPageKey);
});

describe("the focus of the bulk dialog", () => {
  it("enters on Cancel; Enter closes it, unticks nothing and gives the focus back to the row", async () => {
    const { run } = open();
    expect(screen.getByTestId("bulk-cancel")).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(screen.queryByTestId("bulk-action-modal")).toBeNull();
    expect(run).not.toHaveBeenCalled();
    expect(onSelect).not.toHaveBeenCalled();
    expect(screen.getByTestId("row")).toHaveFocus();
  });

  it("goes round with Tab and Shift+Tab in the confirmation, the progress and the result", async () => {
    const { fail } = open({ withRefusal: true });
    const round = async () => {
      for (const keys of ["{Tab}", "{Shift>}{Tab}{/Shift}"]) {
        const seen = new Set<Element | null>();
        for (let i = 0; i < 12; i++) {
          await userEvent.keyboard(keys);
          expect(dialog()).toContainElement(document.activeElement as HTMLElement);
          seen.add(document.activeElement);
        }
        expect(seen.size).toBeGreaterThan(1);
      }
    };
    await round();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    await round();
    await fail();
    expect(await screen.findByTestId("bulk-override")).toBeInTheDocument();
    await round();
  });

  it("stays in the dialog when the focused button leaves, then goes to Close, never to the override", async () => {
    const { fail } = open({ withRefusal: true });
    act(() => screen.getByTestId("bulk-confirm").focus());
    await userEvent.keyboard("{Enter}");
    expect(screen.getByTestId("bulk-progress")).toBeInTheDocument();
    expect(dialog()).toHaveFocus();
    await fail();
    expect(await screen.findByTestId("bulk-result-close")).toHaveFocus();
    expect(screen.getByTestId("bulk-override")).not.toHaveFocus();
  });

  it("leaves the focus on a control that is still there from one phase to the next", async () => {
    const { fail } = open();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    const close = screen.getByRole("button", { name: "Close" });
    act(() => close.focus());
    await fail();
    await screen.findByTestId("bulk-result-close");
    expect(close).toHaveFocus();
  });

  it("takes the focus without a confirmation too, and gives it back", async () => {
    const { succeed } = open({ skipConfirm: true });
    expect(dialog()).toHaveFocus();
    await succeed();
    await waitFor(() => expect(screen.queryByTestId("bulk-action-modal")).toBeNull());
    expect(screen.getByTestId("row")).toHaveFocus();
  });

  it("goes to the list when the row left before the dialog, or leaves after it", async () => {
    const { succeed, dropRow } = open();
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    await succeed();
    await waitFor(() => expect(screen.getByTestId("row")).toHaveFocus());
    dropRow();
    await waitFor(() => expect(screen.getByTestId("list")).toHaveFocus());
  });

  it("goes to the list when the row is gone as it closes", async () => {
    const { dropRow } = open();
    dropRow();
    await userEvent.keyboard("{Enter}");
    expect(screen.getByTestId("list")).toHaveFocus();
  });

  it("leaves the focus where the user moved it once the dialog is closed", async () => {
    const { dropRow } = open();
    await userEvent.keyboard("{Enter}");
    const elsewhere = screen.getByRole("button", { name: "elsewhere" });
    act(() => elsewhere.focus());
    act(() => elsewhere.blur());
    dropRow();
    await act(async () => {});
    expect(document.body).toHaveFocus();
  });
});

describe("the keys of the bulk dialog", () => {
  it("lets no Enter, Space, Delete nor page shortcut out of it", () => {
    open();
    onPageKey.mockClear();
    for (const key of ["Enter", " ", "Delete", "Backspace", "/"]) {
      fireEvent.keyDown(screen.getByTestId("bulk-cancel"), { key });
    }
    expect(onPageKey).not.toHaveBeenCalled();
  });

  it("takes back a key typed while the focus was left on the page", () => {
    open();
    onPageKey.mockClear();
    for (const key of ["Enter", " ", "Delete"]) {
      act(() => screen.getByTestId("row").focus());
      fireEvent.keyDown(screen.getByTestId("row"), { key });
      expect(screen.getByTestId("bulk-cancel")).toHaveFocus();
    }
    expect(onSelect).not.toHaveBeenCalled();
    expect(onPageKey).not.toHaveBeenCalled();
  });

  it("leaves the keys of a modal opened over it alone", () => {
    open();
    const palette = document.body.appendChild(document.createElement("div"));
    palette.setAttribute("aria-modal", "true");
    const field = palette.appendChild(document.createElement("input"));
    field.focus();
    onPageKey.mockClear();
    expect(fireEvent.keyDown(field, { key: "Enter" })).toBe(true);
    expect(onPageKey).toHaveBeenCalledTimes(1);
    expect(field).toHaveFocus();
    palette.remove();
  });

  it("ignores a key held since the opening, and the one held through the closing", async () => {
    open();
    const cancel = screen.getByTestId("bulk-cancel");
    expect(fireEvent.keyDown(cancel, { key: "Enter", repeat: true })).toBe(false);
    await userEvent.keyboard("{Enter>}");
    expect(screen.queryByTestId("bulk-action-modal")).toBeNull();
    fireEvent.keyDown(screen.getByTestId("row"), { key: "Enter", repeat: true });
    expect(onSelect).not.toHaveBeenCalled();
    fireEvent.keyUp(screen.getByTestId("row"), { key: "Enter" });
    fireEvent.keyDown(screen.getByTestId("row"), { key: "Enter" });
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("closes on Escape; an open tooltip closes first, alone", async () => {
    const { fail } = open({ withRefusal: true });
    fireEvent.click(screen.getByTestId("bulk-confirm"));
    await fail();
    act(() => screen.getByRole("button", { name: "why" }).focus());
    expect(await screen.findByRole("tooltip")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(dialog()).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("bulk-action-modal")).toBeNull();
  });

  it("keeps the focus on a press on its backdrop", () => {
    open();
    expect(fireEvent.mouseDown(screen.getByTestId("bulk-action-backdrop"))).toBe(false);
  });
});
