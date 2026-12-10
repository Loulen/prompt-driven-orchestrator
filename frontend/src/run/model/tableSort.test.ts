import { describe, expect, it } from "vitest";
import { nextSort, sortRows } from "./tableSort";

describe("nextSort", () => {
  it("goes asc, desc, then back to the agent's order", () => {
    const a = nextSort(null, 1);
    expect(a).toEqual({ col: 1, dir: "asc" });
    const d = nextSort(a, 1);
    expect(d).toEqual({ col: 1, dir: "desc" });
    expect(nextSort(d, 1)).toBeNull();
    expect(nextSort(d, 0)).toEqual({ col: 0, dir: "asc" });
  });
});

describe("sortRows", () => {
  const rows = [["b", 10], ["a", 9], ["c", ""]] as (string | number)[][];
  it("sorts numbers as numbers, empty cells last either way", () => {
    expect(sortRows(rows, { col: 1, dir: "asc" }).map((r) => r[0])).toEqual(["a", "b", "c"]);
    expect(sortRows(rows, { col: 1, dir: "desc" }).map((r) => r[0])).toEqual(["b", "a", "c"]);
  });
  it("sorts text with embedded numbers naturally", () => {
    const r = [["n10"], ["n2"]];
    expect(sortRows(r, { col: 0, dir: "asc" })).toEqual([["n2"], ["n10"]]);
  });
  it("copies without sort", () => {
    const out = sortRows(rows, null);
    expect(out).toEqual(rows);
    expect(out).not.toBe(rows);
  });
});
