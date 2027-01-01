import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import BulkActionBar from "./BulkActionBar";

describe("BulkActionBar", () => {
  it("shows the count, the domain note, and fires actions / clear", () => {
    const remove = vi.fn();
    const onClear = vi.fn();
    render(
      <BulkActionBar
        count={3}
        live={{ count: 1, note: "1 live run" }}
        actions={[{ key: "delete", label: "Delete", destructive: true, onClick: remove }]}
        onClear={onClear}
      />,
    );
    expect(screen.getByTestId("bulk-count")).toHaveTextContent("3 selected");
    expect(screen.getByTestId("bulk-note")).toHaveAccessibleName("1 live run");
    expect(screen.getByTestId("bulk-note")).toHaveTextContent("1");
    fireEvent.click(screen.getByTestId("bulk-action-delete"));
    expect(remove).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByTestId("bulk-clear"));
    expect(onClear).toHaveBeenCalledTimes(1);
  });

  it("names each action, the icons alone showing", () => {
    render(
      <BulkActionBar count={2} actions={[{ key: "retry", label: "Retry", onClick: () => {} }]} onClear={() => {}} />,
    );
    expect(screen.getByRole("button", { name: "Retry" })).toBe(screen.getByTestId("bulk-action-retry"));
    expect(screen.getByRole("button", { name: "Clear selection" })).toBe(screen.getByTestId("bulk-clear"));
  });

  it("omits the note when none is given", () => {
    render(<BulkActionBar count={1} actions={[]} onClear={() => {}} />);
    expect(screen.queryByTestId("bulk-note")).not.toBeInTheDocument();
  });

  it("disables an action whose valid subset is empty", () => {
    const onClick = vi.fn();
    render(
      <BulkActionBar
        count={2}
        actions={[{ key: "retry", label: "Retry", disabled: true, onClick }]}
        onClear={() => {}}
      />,
    );
    const btn = screen.getByTestId("bulk-action-retry");
    expect(btn).toBeDisabled();
    fireEvent.click(btn);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("shows an action's number beside its icon, then its progress in its place, inert", () => {
    const onClick = vi.fn();
    const action = { key: "archive", label: "Archive 6 runs", count: 6, onClick };
    const bar = (count: number, progress?: { done: number; total: number }) => (
      <BulkActionBar count={count} actions={[{ ...action, progress }, { key: "pause", label: "Pause", onClick }]} onClear={() => {}} />
    );
    const { rerender } = render(bar(4));
    const button = screen.getByTestId("bulk-action-archive");
    expect(button).toHaveTextContent(/^6$/);
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledTimes(1);

    rerender(bar(2, { done: 2, total: 6 }));
    expect(screen.getByTestId("bulk-action-archive")).toBe(button);
    expect(button).toHaveTextContent(/^2\/6$/);
    expect(button).toHaveAttribute("aria-busy", "true");
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledTimes(1);

    // Nothing selected any more: the progress alone, on the same button.
    rerender(bar(0, { done: 3, total: 6 }));
    expect(screen.getAllByRole("button")).toEqual([button]);
    expect(screen.queryByTestId("bulk-count")).toBeNull();
  });
});
