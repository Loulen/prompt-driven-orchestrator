import { fireEvent, render, screen } from "@testing-library/react";
import { Archive } from "lucide-react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RowAction } from "./HoverBar";

/** The app's shortcuts listen on `window`. */
const heard = vi.fn((e: KeyboardEvent) => e.key);
beforeEach(() => {
  heard.mockClear();
  window.addEventListener("keydown", heard);
});
afterEach(() => window.removeEventListener("keydown", heard));

describe.each([
  ["idle", {}],
  ["busy", { busy: true }],
  ["greyed", { disabledReason: "Not yours" }],
])("the keys pressed on a row's action, %s (CORE-773)", (_, state) => {
  const press = (init: KeyboardEventInit) => {
    render(<RowAction icon={Archive} label="Archive" onClick={() => {}} {...state} />);
    fireEvent.keyDown(screen.getByRole("button"), init);
  };

  it.each([{ key: "k", ctrlKey: true }, { key: "/" }, { key: "[" }, { key: "Escape" }])("lets the shortcut $key pass", (init) => {
    press(init);
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it.each(["Enter", " ", "F2", "ArrowLeft", "ArrowRight"])("keeps « %s », a key of the row", (key) => {
    press({ key });
    expect(heard).not.toHaveBeenCalled();
  });
});
