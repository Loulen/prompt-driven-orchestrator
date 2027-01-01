import { describe, expect, it } from "vitest";
import { clearance } from "./toastClearance";

describe("clearance", () => {
  it("is 0 without a footer", () => {
    expect(clearance([], 900, 1)).toBe(0);
    expect(clearance([], 900, 1.2)).toBe(0);
  });

  it("is 8 px above the footer", () => {
    expect(clearance([850], 900, 1)).toBe(58);
  });

  it("counts the highest of several footers, in any order", () => {
    expect(clearance([850, 600, 700], 900, 1)).toBe(308);
  });

  it("is in CSS pixels under the UI scale", () => {
    expect(clearance([840], 900, 1.2)).toBeCloseTo(58);
    expect(clearance([840, 600], 900, 1.2)).toBeCloseTo(258);
  });
});
