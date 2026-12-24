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

describe("clauseText — the value of a variable on a Run (CORE-624)", () => {
  const vars: Record<string, unknown> = { max_iter: 5, modes: "fast" };
  const value = (v: unknown): unknown =>
    Array.isArray(v) ? v.map(value) : typeof v === "string" && v.startsWith("$") && v.slice(1) in vars ? vars[v.slice(1)] : v;

  it("shows an operand's value, its name without a resolver", () => {
    expect(clauseText({ iter: { gte: "$max_iter" } }, asWritten, value)).toBe("iter ≥ 5");
    expect(clauseText({ iter: { gte: "$max_iter" } }, asWritten)).toBe("iter ≥ $max_iter");
  });

  it("resolves each item of a list, and the members of an `any`", () => {
    expect(clauseText({ mode: { in: ["$modes", "slow"] } }, asWritten, value)).toBe("mode in [fast, slow]");
    expect(clauseText({ any: [{ iter: { gte: "$max_iter" } }, { a: { eq: 1 } }] }, asWritten, value)).toBe(
      "iter ≥ 5 or a = 1",
    );
  });

  it("never resolves a field, even one named like a variable", () => {
    expect(clauseText({ $max_iter: { eq: "fast" } }, asWritten, value)).toBe("$max_iter = fast");
  });
});
