import { describe, expect, it } from "vitest";
import { keepSame } from "./keepSame";

const run = (id: string, status = "running") => ({ run_id: id, status, nodes: [{ id: "a", status }] });
const id = (r: { run_id: string }) => r.run_id;

describe("keepSame", () => {
  it("gives the previous object back when the answer says the same", () => {
    const prev = { a: 1, list: [run("1"), run("2")], none: null };
    expect(keepSame(prev, structuredClone(prev))).toBe(prev);
  });

  it("keeps the parts that did not change, and only those", () => {
    const prev = [run("1"), run("2")];
    const next = keepSame(prev, [run("1"), run("2", "failed")]);
    expect(next).not.toBe(prev);
    expect(next).toEqual([run("1"), run("2", "failed")]);
    expect(next[0]).toBe(prev[0]);
    expect(next[1]).not.toBe(prev[1]);
  });

  it("pairs by key: a moved item keeps its object, and the order is the answer's", () => {
    const prev = [run("1"), run("2"), run("3")];
    const next = keepSame(prev, [run("3"), run("1"), run("2")], id);
    expect(next.map(id)).toEqual(["3", "1", "2"]);
    expect(next[0]).toBe(prev[2]);
    expect(next).not.toBe(prev);
  });

  it("sees an item gone, a key gone, a key added as undefined and a changed type", () => {
    expect(keepSame([run("1"), run("2")], [run("1")], id)).toEqual([run("1")]);
    const prev: Record<string, unknown> = { a: 1, b: 2 };
    expect(keepSame(prev, { a: 1 })).toEqual({ a: 1 });
    expect(Object.keys(keepSame<Record<string, unknown>>({ a: 1 }, { b: undefined }))).toEqual(["b"]);
    expect(keepSame<unknown>([1], { 0: 1 })).toEqual({ 0: 1 });
    expect(keepSame<unknown>(null, { a: 1 })).toEqual({ a: 1 });
    expect(keepSame<unknown>({ a: 1 }, null)).toBeNull();
  });
});
