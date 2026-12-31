import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { isDrawable, MAX_PIE_SLICES, MAX_SERIES, toRows, type ChartSpec } from "./chartData";

const pie = (slices: number): ChartSpec => ({
  kind: "pie",
  labels: Array.from({ length: slices }, (_, i) => `S${i + 1}`),
  series: [{ name: "Share", values: Array.from({ length: slices }, (_, i) => i + 1) }],
});
const line: ChartSpec = { kind: "line", labels: ["Mon", "Tue"], series: [{ name: "A", values: [1, 2] }, { name: "B", values: [3, 4] }] };

describe("isDrawable", () => {
  it("accepts a line with two series", () => expect(isDrawable(line)).toBe(true));
  it("accepts a pie with 7 slices", () => expect(isDrawable(pie(7))).toBe(true));
  it.each([
    ["no label", { ...line, labels: [], series: [{ name: "A", values: [] }] }],
    ["no series", { ...line, series: [] }],
    ["a short series", { ...line, series: [{ name: "A", values: [1] }] }],
    ["a NaN", { ...line, series: [{ name: "A", values: [1, NaN] }] }],
    ["too many series", { ...line, series: Array.from({ length: 7 }, (_, i) => ({ name: `s${i}`, values: [1, 2] })) }],
    ["a negative pie", { ...line, kind: "pie", series: [{ name: "A", values: [-1, 2] }] }],
    ["an all-zero pie", { ...line, kind: "pie", series: [{ name: "A", values: [0, 0] }] }],
    ["a pie with 8 slices", pie(8)],
    ["a scatter with text x", { ...line, kind: "scatter" }],
  ] as [string, ChartSpec][])("refuses %s", (_n, spec) => expect(isDrawable(spec)).toBe(false));
  it("accepts a scatter with numeric x", () =>
    expect(isDrawable({ kind: "scatter", labels: ["1", "2.5"], series: [{ name: "A", values: [3, 4] }] })).toBe(true));
});

// An agent only knows the limits its guide states (the `pdo-components` skill).
it("the guide given to agents states the limits of a chart", () => {
  const guide = readFileSync(join(import.meta.dirname, "../../../../crates/pdo-skill/src/domain/seed/pdo-components.md"), "utf8");
  expect(guide).toContain(`At most ${MAX_SERIES} series, and ${MAX_PIE_SLICES} slices in a pie`);
});

describe("toRows", () => {
  it("keys series by position so names never collide with recharts keys", () => {
    expect(toRows(line)[1]).toEqual({ label: "Tue", s0: 2, s1: 4 });
  });
  it("adds a numeric x for a scatter", () => {
    expect(toRows({ kind: "scatter", labels: ["2"], series: [{ name: "A", values: [5] }] })[0]).toEqual({ label: "2", s0: 5, x: 2 });
  });
});
