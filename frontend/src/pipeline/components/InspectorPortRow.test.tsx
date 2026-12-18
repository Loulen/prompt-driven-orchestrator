import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import InspectorPortRow from "./InspectorPortRow";

function Wrapper({ children }: { children: React.ReactNode }) {
  return <>{children}</>;
}

describe("InspectorPortRow — I1 hairline layout", () => {
  const baseProps = {
    port: { name: "in" },
    onUpdate: vi.fn(),
    onRemove: vi.fn(),
  };

  it("renders one line: the name field, then the delete button", () => {
    render(<InspectorPortRow {...baseProps} />, { wrapper: Wrapper });
    const row = screen.getByTestId("inspector-port-in");
    expect(row.querySelector("input[aria-label='Port name']")).toHaveValue("in");
    expect(row.querySelector("button[aria-label='Delete port']")).toBeTruthy();
  });

  it("offers neither a side (L/T/R/B) nor a repeated toggle", () => {
    render(<InspectorPortRow {...baseProps} />, { wrapper: Wrapper });
    expect(screen.queryByRole("switch", { name: /repeated/i })).toBeNull();
    expect(screen.queryByText("rpt")).toBeNull();
    for (const side of ["left", "top", "right", "bottom"]) {
      expect(screen.queryByTitle(side)).toBeNull();
    }
  });

  it("renders its trailing controls between the name and the delete button", () => {
    render(
      <InspectorPortRow {...baseProps}>
        <select data-testid="trailing" />
      </InspectorPortRow>,
      { wrapper: Wrapper },
    );
    const row = screen.getByTestId("inspector-port-in");
    const trailing = screen.getByTestId("trailing");
    const remove = screen.getByLabelText("Delete port");
    expect(row.contains(trailing)).toBe(true);
    expect(trailing.compareDocumentPosition(remove) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  // CORE-88: nothing moves while typing; the rename applies on ↵ or blur.
  it("applies the name on Enter, not while typing", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow {...baseProps} onUpdate={onUpdate} />, { wrapper: Wrapper });
    const input = screen.getByDisplayValue("in");
    fireEvent.change(input, { target: { value: "review" } });
    expect(onUpdate).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith({ name: "review" });
  });

  it("applies the name when the field loses focus", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow {...baseProps} onUpdate={onUpdate} />, { wrapper: Wrapper });
    const input = screen.getByDisplayValue("in");
    fireEvent.change(input, { target: { value: " review " } });
    fireEvent.blur(input);
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith({ name: "review" });
  });

  it("Escape cancels the rename", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow {...baseProps} onUpdate={onUpdate} />, { wrapper: Wrapper });
    const input = screen.getByDisplayValue("in");
    input.focus();
    fireEvent.change(input, { target: { value: "review" } });
    // The browser blurs the field from inside the Escape handler, before the
    // cancel has rendered.
    fireEvent.keyDown(input, { key: "Escape" });
    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByDisplayValue("in")).toBeTruthy();
  });

  it("refuses a name another port of the node already has, keeping the old one", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow {...baseProps} onUpdate={onUpdate} takenNames={["verdict"]} />, {
      wrapper: Wrapper,
    });
    const input = screen.getByDisplayValue("in");
    fireEvent.change(input, { target: { value: "verdict" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByTestId("port-rename-refusal").textContent).toContain('"verdict" is taken on this node');
    fireEvent.blur(input);
    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByDisplayValue("in")).toBeTruthy();
  });

  // The refusal can sit below the visible part of the inspector (an output card
  // shows it under its Expected content row): bring it into view.
  it("scrolls the refusal into view when it appears", () => {
    const scroll = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scroll;
    try {
      render(<InspectorPortRow {...baseProps} takenNames={["verdict"]} />, { wrapper: Wrapper });
      const input = screen.getByDisplayValue("in");
      fireEvent.change(input, { target: { value: "verdict" } });
      expect(scroll).not.toHaveBeenCalled();
      fireEvent.blur(input);
      const refusal = screen.getByTestId("port-rename-refusal");
      expect(scroll).toHaveBeenCalledExactlyOnceWith({ block: "nearest" });
      expect(scroll.mock.instances[0]).toBe(refusal);
    } finally {
      Element.prototype.scrollIntoView = original;
    }
  });

  it("refuses an empty name", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow {...baseProps} onUpdate={onUpdate} />, { wrapper: Wrapper });
    const input = screen.getByDisplayValue("in");
    fireEvent.change(input, { target: { value: "  " } });
    fireEvent.blur(input);
    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByTestId("port-rename-refusal")).toBeTruthy();
    expect(screen.getByDisplayValue("in")).toBeTruthy();
  });

  it("announces a pending rename of a wired port, with what follows it", () => {
    render(<InspectorPortRow {...baseProps} wiring={{ edges: 2, inputsOf: ["builder", "reviewer"] }} />, {
      wrapper: Wrapper,
    });
    expect(screen.queryByTestId("port-rename-pending")).toBeNull();
    fireEvent.change(screen.getByDisplayValue("in"), { target: { value: "in-v2" } });
    const notice = screen.getByTestId("port-rename-pending").textContent ?? "";
    expect(notice).toContain("in → in-v2");
    expect(notice).toContain("2 edges follow");
    expect(notice).toContain("the input in of builder and reviewer is renamed");
  });

  it("announces nothing for an unwired port", () => {
    render(<InspectorPortRow {...baseProps} wiring={{ edges: 0, inputsOf: [] }} />, { wrapper: Wrapper });
    fireEvent.change(screen.getByDisplayValue("in"), { target: { value: "in-v2" } });
    expect(screen.queryByTestId("port-rename-pending")).toBeNull();
  });

  it("delete button fires onRemove", () => {
    const onRemove = vi.fn();
    render(<InspectorPortRow {...baseProps} onRemove={onRemove} />, { wrapper: Wrapper });
    fireEvent.click(screen.getByLabelText("Delete port"));
    expect(onRemove).toHaveBeenCalled();
  });

  it("applies highlight styling when highlighted", () => {
    render(<InspectorPortRow {...baseProps} highlighted />, { wrapper: Wrapper });
    const row = screen.getByTestId("inspector-port-in");
    expect(row).toHaveAttribute("data-hl", "true");
  });

  it("has port-row CSS class for design compatibility", () => {
    render(<InspectorPortRow {...baseProps} />, { wrapper: Wrapper });
    const row = screen.getByTestId("inspector-port-in");
    expect(row.className).toContain("port-row");
  });
});
