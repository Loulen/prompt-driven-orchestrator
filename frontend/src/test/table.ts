import { expect } from "vitest";

/** Each case of a table by its name, with what the rule answers. */
export const table = <In, Out>(cases: Record<string, [In, Out]>, rule: (input: In) => Out) =>
  expect(Object.fromEntries(Object.entries(cases).map(([name, [input]]) => [name, rule(input)]))).toEqual(
    Object.fromEntries(Object.entries(cases).map(([name, [, out]]) => [name, out])),
  );
