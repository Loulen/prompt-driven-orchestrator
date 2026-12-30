import { describe, it, expect } from "vitest";
import { conditionValueText, encodesSame, parseConditionValue, typeHintFor } from "./conditionValue";
import type { ConditionRow, Operator } from "./whenClause";

const parse = (value: string, op: Operator = "in", valueType?: ConditionRow["valueType"]) =>
  parseConditionValue({ op, value, valueType });

describe("parseConditionValue", () => {
  it.each(["in", "not_in"] as const)("reads the numbers of a list as numbers under %s", (op) => {
    expect(parse("3, 4", op)).toEqual([3, 4]);
  });

  it("gives each item of a list the type a single value would have", () => {
    expect(parse("1.5, -2, PASS, $max")).toEqual([1.5, -2, "PASS", "$max"]);
    expect(parse("1.5", "eq")).toBe(1.5);
    expect(parse("PASS", "eq")).toBe("PASS");
  });

  it("keeps every item a text on a field declared as text", () => {
    expect(parse("2, 3", "in", "string")).toEqual(["2", "3"]);
    expect(parse("[2, 3]", "in", "string")).toEqual(["2", "3"]);
  });

  it("accepts a JSON array of texts and numbers, and splits anything else on commas", () => {
    expect(parse('["a, b", "c"]')).toEqual(["a, b", "c"]);
    expect(parse('["3", 4]')).toEqual(["3", 4]);
    expect(parse("[true]")).toEqual(["[true]"]);
    expect(parse('["a", ')).toEqual(['["a"']);
    expect(parse("")).toEqual([]);
    expect(parse("3, 4,")).toEqual([3, 4]);
  });
});

describe("conditionValueText", () => {
  it("shows a list as it is typed", () => {
    expect(conditionValueText(["PASS", "FAIL"])).toBe("PASS, FAIL");
    expect(conditionValueText([3, 4])).toBe("3, 4");
    expect(conditionValueText([])).toBe("");
  });

  it("shows as JSON a list its plain text would not give back", () => {
    expect(conditionValueText(["3", "4"])).toBe('["3","4"]');
    expect(conditionValueText(["a, b"])).toBe('["a, b"]');
    expect(conditionValueText([""])).toBe('[""]');
  });

  it("shows a single value as is", () => {
    expect(conditionValueText(1.5)).toBe("1.5");
    expect(conditionValueText(true)).toBe("true");
    expect(conditionValueText("PASS")).toBe("PASS");
  });
});

describe("encodesSame", () => {
  it("holds between two texts of one value, not between a number and its text", () => {
    expect(encodesSame({ op: "in", value: "PASS," }, { op: "in", value: "PASS" })).toBe(true);
    expect(encodesSame({ op: "eq", value: "1." }, { op: "eq", value: "1" })).toBe(true);
    expect(encodesSame({ op: "in", value: "2, 3", valueType: "string" }, { op: "in", value: '["2","3"]' })).toBe(true);
    expect(encodesSame({ op: "in", value: "2, 3" }, { op: "in", value: '["2","3"]' })).toBe(false);
  });
});

describe("typeHintFor", () => {
  it("marks only the values their text alone would change", () => {
    expect(typeHintFor(true)).toBe("bool");
    expect(typeHintFor("42")).toBe("string");
    expect(typeHintFor("PASS")).toBeUndefined();
    expect(typeHintFor(42)).toBeUndefined();
    expect(typeHintFor(["3"])).toBeUndefined();
  });
});
