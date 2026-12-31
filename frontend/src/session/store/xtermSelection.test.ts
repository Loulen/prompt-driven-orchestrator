// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Terminal } from "@xterm/xterm";
import { wireSelection } from "./xtermSelection";

// The real xterm, not a double: these tests are about when it stays silent, so
// that an upgrade which changes it is seen here. jsdom has no layout for a mouse
// drag: `term.select` makes the selection, and the end of the gesture is sent apart.
describe("wireSelection", () => {
  let term: Terminal;
  let element: HTMLElement;
  let onChange: ReturnType<typeof vi.fn<(hasSelection: boolean) => void>>;
  let stop: () => void;

  beforeEach(async () => {
    // xterm's browser services want matchMedia; jsdom has none.
    vi.stubGlobal("matchMedia", () => ({
      matches: false,
      addEventListener() {},
      removeEventListener() {},
      addListener() {},
      removeListener() {},
    }));
    element = document.body.appendChild(document.createElement("div"));
    term = new Terminal({ cols: 40, rows: 5 });
    term.open(element);
    await new Promise<void>((resolve) => term.write("cargo build", resolve));
    onChange = vi.fn<(hasSelection: boolean) => void>();
    stop = wireSelection(term, onChange);
  });

  afterEach(() => {
    stop();
    term.dispose();
    element.remove();
    vi.unstubAllGlobals();
  });

  const endGesture = (type: "mouseup" | "contextmenu") =>
    document.dispatchEvent(new MouseEvent(type, { bubbles: true }));

  it.each([
    ["a copy", "mouseup", () => term.clearSelection()],
    ["a typed key", "mouseup", () => term.input("x")],
    // A right-click selects the word on macOS, whose menu may keep the mouseup.
    ["a copy, by a right-click", "contextmenu", () => term.clearSelection()],
  ] as const)("reports the same cells selected again after %s", (_, gesture, clear) => {
    term.select(0, 0, 5);
    expect(onChange).toHaveBeenLastCalledWith(true);
    clear();
    expect(onChange).toHaveBeenLastCalledWith(false);

    term.select(0, 0, 5);
    endGesture(gesture);
    expect(term.getSelection()).toBe("cargo");
    expect(onChange).toHaveBeenLastCalledWith(true);
  });

  it("reports nothing selected after a click that selects nothing, and once the selection is cleared", () => {
    endGesture("mouseup");
    expect(onChange.mock.calls).toEqual([[false]]);

    term.select(0, 0, 5);
    term.clearSelection();
    expect(onChange).toHaveBeenLastCalledWith(false);
  });

  it("reports nothing any more once stopped", () => {
    stop();
    term.select(0, 0, 5);
    endGesture("mouseup");
    endGesture("contextmenu");
    expect(onChange).not.toHaveBeenCalled();
  });
});
