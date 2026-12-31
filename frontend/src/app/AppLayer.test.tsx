import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { useIsBehind } from "../shared/lib/behindLayer";
import AppLayer from "./AppLayer";

function Form() {
  const [text, setText] = useState("");
  return (
    <div role="dialog" aria-label="Form" tabIndex={-1}>
      <input aria-label="name" value={text} onChange={(e) => setText(e.target.value)} />
      <output>{useIsBehind() ? "behind" : "in front"}</output>
    </div>
  );
}

function Host({ behind, returnFocus, withForm = true }: { behind: boolean; returnFocus?: boolean; withForm?: boolean }) {
  return (
    <>
      <button type="button">outside</button>
      <AppLayer behind={behind} behindClassName="invisible" returnFocus={returnFocus} data-testid="layer">
        {withForm && <Form />}
      </AppLayer>
    </>
  );
}

describe("AppLayer", () => {
  it("behind, is inert and takes its class; in front, has neither; what it holds is kept", () => {
    const { rerender } = render(<Host behind={false} />);
    const layer = screen.getByTestId("layer");
    fireEvent.change(screen.getByLabelText("name"), { target: { value: "typed" } });
    expect(layer).not.toHaveAttribute("inert");
    expect(layer).not.toHaveClass("invisible");
    expect(screen.getByRole("status")).toHaveTextContent("in front");

    rerender(<Host behind />);
    expect(layer).toHaveAttribute("inert");
    expect(layer).toHaveClass("invisible");
    expect(layer.querySelector("output")).toHaveTextContent("behind");
    expect(layer.querySelector("input")).toHaveValue("typed");

    rerender(<Host behind={false} />);
    expect(layer).not.toHaveAttribute("inert");
    expect(layer).not.toHaveClass("invisible");
    expect(screen.getByLabelText("name")).toHaveValue("typed");
  });

  it("with returnFocus, lets go of the focus behind and takes it back in front", () => {
    const { rerender } = render(<Host behind={false} returnFocus />);
    const input = screen.getByLabelText("name");
    input.focus();
    rerender(<Host behind returnFocus />);
    expect(input).not.toHaveFocus();
    // Even from a control of the top bar, which closed the surface.
    screen.getByRole("button", { name: "outside" }).focus();
    rerender(<Host behind={false} returnFocus />);
    expect(input).toHaveFocus();
  });

  it("with returnFocus, falls back on its dialog when the last control is gone or disabled", () => {
    const { rerender } = render(<Host behind={false} returnFocus />);
    const input = screen.getByLabelText<HTMLInputElement>("name");
    input.focus();
    rerender(<Host behind returnFocus />);
    input.disabled = true;
    rerender(<Host behind={false} returnFocus />);
    expect(screen.getByRole("dialog")).toHaveFocus();
  });

  it("closed while behind, or without returnFocus, leaves the focus alone", () => {
    const { rerender } = render(<Host behind={false} returnFocus />);
    const outside = screen.getByRole("button", { name: "outside" });
    screen.getByLabelText("name").focus();
    rerender(<Host behind returnFocus />);
    outside.focus();
    rerender(<Host behind={false} returnFocus withForm={false} />);
    expect(outside).toHaveFocus();

    rerender(<Host behind={false} />);
    screen.getByLabelText("name").focus();
    rerender(<Host behind />);
    outside.focus();
    rerender(<Host behind={false} />);
    expect(outside).toHaveFocus();
  });
});
