import { describe, expect, it } from "vitest";
import { conditionLabel, conditionPredicates } from "./conditionLabel";

describe("conditionLabel", () => {
  it.each([
    [{ verdict: { eq: "Pass" } }, "Verdict = Pass"],
    [{ verdict: { neq: "Fail" } }, "Verdict ≠ Fail"],
    [{ iter: { lt: 3 } }, "Iter < 3"],
    [{ iter: { lte: 3 } }, "Iter ≤ 3"],
    [{ score: { gt: 0.5 } }, "Score > 0.5"],
    [{ score: { gte: 0.5 } }, "Score ≥ 0.5"],
    [{ verdict: { in: ["Pass", "Warn"] } }, "Verdict in [Pass, Warn]"],
    [{ verdict: { not_in: ["Fail", "Skip"] } }, "Verdict not in [Fail, Skip]"],
    [{ has_design_work: { eq: true } }, "Has design work = true"],
    [{ "design.has_design_work": { eq: true } }, "design.has_design_work = true"],
  ])("reads %j as %s", (when, label) => {
    expect(conditionLabel(when, false)).toBe(label);
  });

  it("joins several predicates with and", () => {
    expect(conditionLabel({ verdict: { eq: "Pass" }, iter: { lt: 3 } }, false)).toBe(
      "Verdict = Pass and Iter < 3",
    );
    expect(conditionLabel({ score: { gte: 1, lt: 5 } }, false)).toBe("Score ≥ 1 and Score < 5");
  });

  it("reads the fallback edge as else, and an unconditional one as always", () => {
    expect(conditionLabel(null, true)).toBe("else");
    expect(conditionLabel(undefined, false)).toBe("always");
    expect(conditionLabel({}, false)).toBe("always");
  });

  it("shows what is not the grammar's map as written", () => {
    expect(conditionLabel("x > 1", false)).toBe("x > 1");
  });

  it("reads the disjunction `any` as « A or B », each member a simple condition (CORE-537)", () => {
    expect(
      conditionLabel({ any: [{ verdict: { eq: "Pass" } }, { score: { gt: 1 } }] }, false),
    ).toBe("Verdict = Pass or Score > 1");
  });

  it("brackets an `any` that sits beside other predicates", () => {
    expect(
      conditionLabel({ any: [{ a: { eq: 1 } }, { b: { eq: 2 } }], c: { eq: 3 } }, false),
    ).toBe("(A = 1 or B = 2) and C = 3");
  });
});

describe("conditionPredicates", () => {
  it("lists one row per predicate, in the grammar's words", () => {
    expect(conditionPredicates({ verdict: { in: ["a", "b"] }, iter: { gte: 2 } })).toEqual([
      { field: "verdict", op: "in", value: "a, b" },
      { field: "iter", op: "gte", value: "2" },
    ]);
  });
  it("reads an `any` as one row, « A or B », never as raw JSON (CORE-537)", () => {
    expect(conditionPredicates({ any: [{ verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] })).toEqual([
      { field: "any", op: "", value: "Verdict = Pass or Iter ≥ 5" },
    ]);
  });
  it("is empty without a clause", () => {
    expect(conditionPredicates(null)).toEqual([]);
  });
});

describe("a `$var` operand on a Run (CORE-624)", () => {
  const value = (v: unknown) => (v === "$max_iter" ? 5 : v);

  it("labels the condition with the value, the predicate's detail too", () => {
    expect(conditionLabel({ iter: { gte: "$max_iter" } }, false, value)).toBe("Iter ≥ 5");
    expect(conditionPredicates({ iter: { gte: "$max_iter" } }, value)).toEqual([{ field: "iter", op: "gte", value: "5" }]);
    expect(conditionPredicates({ any: [{ iter: { gte: "$max_iter" } }] }, value)[0].value).toBe("Iter ≥ 5");
  });

  it("keeps the name without a reader", () => {
    expect(conditionLabel({ iter: { gte: "$max_iter" } }, false)).toBe("Iter ≥ $max_iter");
    expect(conditionPredicates({ iter: { gte: "$max_iter" } })[0].value).toBe("$max_iter");
  });
});
