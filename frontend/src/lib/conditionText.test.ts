import { describe, expect, it } from "vitest";
import { clauseText, disjunctionText } from "./conditionText";

const asWritten = (field: string) => field;

describe("clauseText — the disjunction `any` (CORE-537)", () => {
  it("reads each member as a simple condition, joined by « or »", () => {
    expect(clauseText({ any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] }, asWritten)).toBe(
      "Verdict = Pass or iter ≥ 5",
    );
  });

  it("reads an empty `any` as never, the runtime never takes it, even beside a predicate", () => {
    expect(clauseText({ any: [] }, asWritten)).toBe("never");
    expect(clauseText({ any: [], c: { eq: 3 } }, asWritten)).toBe("never and c = 3");
  });

  it("shows a member that is not a clause map as written, never key by key", () => {
    expect(disjunctionText([["x", "y"], { a: { eq: 1 } }], asWritten)).toBe('["x","y"] or a = 1');
  });

  it("spells fields with the given label", () => {
    expect(clauseText({ any: [{ a: { lt: 1 } }] }, (f) => f.toUpperCase())).toBe("A < 1");
  });
});
