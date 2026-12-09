import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import LintBanner, { type LintBannerItem } from "./LintBanner";

const lint = (message: string, i = 0): LintBannerItem => ({
  id: `lint:${i}`,
  kind: "lint",
  message,
});
const nudge = (id: string, message: string): LintBannerItem => ({
  id,
  kind: "nudge",
  message,
});

const noop = () => {};

describe("LintBanner", () => {
  it("renders nothing when items array is empty", () => {
    const { container } = render(<LintBanner items={[]} onDismiss={noop} />);
    expect(container.firstChild).toBeNull();
  });

  it("renders diagnostic messages", () => {
    render(
      <LintBanner
        items={[lint("node 'reviewer': unknown node type 'merge', defaulting to 'agent'")]}
        onDismiss={noop}
      />,
    );
    expect(screen.getByText(/unknown node type 'merge'/)).toBeInTheDocument();
  });

  it("sets the code a diagnostic quotes in backticks as code, without the backticks", () => {
    render(
      <LintBanner
        items={[lint("edge 'c.out -> end.result' never fires: write its `when:` as a mapping")]}
        onDismiss={noop}
      />,
    );
    const code = screen.getByText("when:");
    expect(code.tagName).toBe("CODE");
    expect(screen.getByTestId("lint-banner").textContent).not.toContain("`");
  });

  it("shows the count and the first diagnostic on one line, the others on Show", () => {
    render(
      <LintBanner items={[lint("first warning", 0), lint("second warning", 1)]} onDismiss={noop} />,
    );
    expect(screen.getByText("first warning")).toBeInTheDocument();
    expect(screen.getByText("2")).toBeInTheDocument();
    expect(screen.queryByText("second warning")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Show/ }));
    expect(screen.getByText("second warning")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Hide/ }));
    expect(screen.queryByText("second warning")).toBeNull();
  });

  it("offers Show for a single issue its line cuts, and unfolds it whole", () => {
    const scroll = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(400);
    const client = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(200);
    try {
      render(<LintBanner items={[lint("a long warning whose fix sits at its end")]} onDismiss={noop} />);
      const msg = screen.getByText(/a long warning/);
      expect(msg).not.toHaveClass("cv-line__msg--full");
      fireEvent.click(screen.getByRole("button", { name: /Show/ }));
      expect(msg).toHaveClass("cv-line__msg--full");
      fireEvent.click(screen.getByRole("button", { name: /Hide/ }));
      expect(msg).not.toHaveClass("cv-line__msg--full");
    } finally {
      scroll.mockRestore();
      client.mockRestore();
    }
  });

  it("offers no Show for a single issue that fits its line", () => {
    render(<LintBanner items={[lint("short")]} onDismiss={noop} />);
    expect(screen.queryByRole("button", { name: /Show/ })).toBeNull();
  });

  it("has the lint-banner testid", () => {
    render(<LintBanner items={[lint("some warning")]} onDismiss={noop} />);
    expect(screen.getByTestId("lint-banner")).toBeInTheDocument();
  });

  it("renders a dismiss × on a nudge row but NOT on a lint row (#268)", () => {
    render(
      <LintBanner
        items={[lint("a correctness warning"), nudge("fanout:worker", "consider fanning out")]}
        onDismiss={noop}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: /Show/ }));
    // The nudge row carries the dismiss button…
    expect(screen.getByTestId("lint-banner-dismiss-fanout:worker")).toBeInTheDocument();
    // …and it is the ONLY dismiss affordance (lint rows have none).
    expect(screen.getAllByLabelText("Dismiss suggestion")).toHaveLength(1);
  });

  it("fires onDismiss with the row's id when the × is clicked (#268)", () => {
    const onDismiss = vi.fn();
    render(
      <LintBanner items={[nudge("fanout:worker", "consider fanning out")]} onDismiss={onDismiss} />,
    );
    fireEvent.click(screen.getByTestId("lint-banner-dismiss-fanout:worker"));
    expect(onDismiss).toHaveBeenCalledExactlyOnceWith("fanout:worker");
  });
});
