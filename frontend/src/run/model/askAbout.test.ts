import { describe, expect, it } from "vitest";
import { askAboutText, withPrefill } from "./askAbout";

describe("askAboutText", () => {
  it("opens the sentence on the part and leaves it unfinished", () => {
    expect(askAboutText("Billing API")).toBe("À propos de Billing API : ");
  });
  it("collapses the whitespace of a title written over several lines", () => {
    expect(askAboutText("  Billing \n API ")).toBe("À propos de Billing API : ");
  });
});

describe("withPrefill", () => {
  it("fills an empty box", () => expect(withPrefill("  ", "À propos de X : ")).toBe("À propos de X : "));
  it("keeps what the person wrote and goes under it", () => expect(withPrefill("Hello\n", "À propos de X : ")).toBe("Hello\nÀ propos de X : "));
});
