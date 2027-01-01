import { describe, expect, it } from "vitest";
import { giveFocusBack, givenBack, markFocusGivenBack } from "./focusGivenBack";

describe("focusGivenBack", () => {
  it("counts the opener's focus as given back, not another element's", () => {
    const opener = document.createElement("button");
    const other = document.createElement("button");
    document.body.append(opener, other);
    markFocusGivenBack(opener);
    expect(givenBack(opener)).toBe(true);
    expect(givenBack(other)).toBe(false);
  });

  // A full test run: a dialog opened with nothing focused had the body as its
  // opener, and every tooltip of the next test stayed shut for 500 ms.
  it("ignores a body opener, which would hold every element", () => {
    const button = document.createElement("button");
    document.body.append(button);
    markFocusGivenBack(document.body);
    expect(givenBack(button)).toBe(false);
  });
});

describe("giveFocusBack", () => {
  /** A list row whose button shows while the row has the focus: jsdom does not know `display: none`. */
  function row() {
    const line = document.createElement("div");
    line.tabIndex = 0;
    const button = document.createElement("button");
    line.append(button);
    document.body.append(line);
    button.focus = () => {
      if (line.contains(document.activeElement)) HTMLElement.prototype.focus.call(button);
    };
    return { line, button };
  }

  it("reaches a row's button hidden while the row has not the focus, its tooltip shut", () => {
    const { button } = row();
    giveFocusBack(button);
    expect(button).toHaveFocus();
    expect(givenBack(button)).toBe(true);
  });

  it("moves nothing for an opener gone from the page", () => {
    const { line, button } = row();
    const other = document.createElement("button");
    document.body.append(other);
    other.focus();
    line.remove();
    giveFocusBack(button);
    giveFocusBack(null);
    expect(other).toHaveFocus();
  });
});
