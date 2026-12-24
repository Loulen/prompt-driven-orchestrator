import { describe, expect, it } from "vitest";
import { resolveOperand, runVariableLookup, runVariableValue } from "./runVariables";

const pipeline = { variables: { max_iter: { default: 5 }, mode: { default: "fast" } } };

describe("runVariableValue", () => {
  it("reads the value the Run was launched with first", () => {
    expect(runVariableValue("max_iter", pipeline, { variables: { max_iter: 3 } })).toBe(3);
  });

  it("falls back to the declared default for a variable left on it", () => {
    expect(runVariableValue("max_iter", pipeline, { variables: {} })).toBe(5);
    expect(runVariableValue("max_iter", pipeline, null)).toBe(5);
  });

  it("is undefined for a variable nothing declares", () => {
    expect(runVariableValue("nope", pipeline, { variables: {} })).toBeUndefined();
    expect(runVariableValue("max_iter", null, null)).toBeUndefined();
  });
});

describe("resolveOperand", () => {
  const lookup = runVariableLookup(pipeline, { variables: { max_iter: 3 } });

  it("gives a `$name` operand its value", () => {
    expect(resolveOperand("$max_iter", lookup)).toBe(3);
    expect(resolveOperand("$mode", lookup)).toBe("fast");
  });

  it("keeps a `$name` nothing resolves as written", () => {
    expect(resolveOperand("$nope", lookup)).toBe("$nope");
  });

  it("resolves a list item by item", () => {
    expect(resolveOperand(["$mode", "slow", "$nope"], lookup)).toEqual(["fast", "slow", "$nope"]);
  });

  it("leaves any other operand as is", () => {
    expect(resolveOperand(4, lookup)).toBe(4);
    expect(resolveOperand("Pass", lookup)).toBe("Pass");
    expect(resolveOperand(true, lookup)).toBe(true);
  });
});
