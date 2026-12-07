import { describe, expect, it } from "vitest";
import { askAboutText, withPrefill } from "./askAbout";

describe("askAboutText", () => {
  it("opens the sentence on the part and leaves it unfinished", () => {
    expect(askAboutText("Billing API")).toBe("About Billing API: ");
  });
  it("collapses the whitespace of a title written over several lines", () => {
    expect(askAboutText("  Billing \n API ")).toBe("About Billing API: ");
  });
});

describe("withPrefill", () => {
  it("fills an empty box", () => expect(withPrefill("  ", "About X: ")).toBe("About X: "));
  it("keeps what the person wrote and goes under it", () => expect(withPrefill("Hello\n", "About X: ")).toBe("Hello\nAbout X: "));
});
