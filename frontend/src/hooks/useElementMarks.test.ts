import { describe, expect, it } from "vitest";
import { contributionElementId, DEFAULT_APPEARANCE, effectiveDefaults, isVisible, withElement, type Appearance } from "../lib/appearance";
import { hasSecondLine } from "../run/model/runRowElements";
import { elementMarks } from "./useElementMarks";

const quiet = contributionElementId("runs.list", "test:quiet");
const defaults = effectiveDefaults([quiet]);

describe("the marks of an Élément masquable", () => {
  it("leave out a contribution hidden by default, and draw it once the user shows it", () => {
    expect(elementMarks(DEFAULT_APPEARANCE, null, quiet, defaults)).toBeNull();
    const shown = withElement(DEFAULT_APPEARANCE, quiet, true, defaults);
    expect(elementMarks(shown, null, quiet, defaults)).toEqual({});
  });

  it("bring a contribution hidden by default back as a ghost while its switch points to it", () => {
    expect(elementMarks(DEFAULT_APPEARANCE, { pointed: null, sample: false }, quiet, defaults)).toBeNull();
    expect(elementMarks(DEFAULT_APPEARANCE, { pointed: quiet, sample: false }, quiet, defaults)).toEqual({
      "data-element": quiet,
      "data-pointed": true,
      "data-ghost": true,
    });
  });
});

describe("the second line of a Run's row", () => {
  it("does not count a contribution hidden by default", () => {
    const allHidden = withElement(
      withElement(withElement(DEFAULT_APPEARANCE, "runs.list.pipeline", false, defaults), "runs.list.duration", false, defaults),
      "runs.list.ext.test:badge",
      false,
      defaults,
    );
    const contributions = ["runs.list.ext.test:badge", quiet];
    const shownIn = (appearance: Appearance) => (id: string) => isVisible(appearance, id, defaults);
    expect(hasSecondLine(shownIn(allHidden), contributions)).toBe(false);
    expect(hasSecondLine(shownIn(withElement(allHidden, quiet, true, defaults)), contributions)).toBe(true);
  });
});
