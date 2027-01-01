import { beforeEach, describe, expect, it } from "vitest";
import { renamesAnswered, renamingRow, rowKeys, usePipelineRows } from "./pipelineRows";

const keysOf = (...listed: string[]) => Object.fromEntries(rowKeys(listed, usePipelineRows.getState().renamed));
const rename = (from: string, to: string | undefined, listed: string[]) =>
  renamingRow(from, () => listed, Promise.resolve(to === undefined ? undefined : { id: to }));

beforeEach(() => usePipelineRows.setState({ renamed: [] }));

describe("the keys of the Pipelines rows", () => {
  it("are the ids, until a Rename: the row then keeps its key, before and after the list follows", async () => {
    expect(keysOf("a", "other")).toEqual({ a: "a", other: "other" });
    await rename("a", "b", ["a", "other"]);
    expect(keysOf("a", "other")).toEqual({ a: "a", other: "other" });
    expect(keysOf("b", "other")).toEqual({ b: "a", other: "other" });
    await rename("b", "c", ["b", "other"]);
    expect(keysOf("b")).toEqual({ b: "a" });
    expect(keysOf("c")).toEqual({ c: "a" });
    await rename("c", "a", ["c"]);
    expect(keysOf("a")).toEqual({ a: "a" });
  });

  it("differ when another pipeline takes an id a renamed one left", async () => {
    await rename("a", "b", ["a"]);
    await rename("b", "c", ["b"]);
    expect(keysOf("a", "b", "c")).toEqual({ a: "a'", b: "b", c: "a" });
  });

  it("do not change for a name that keeps the id, nor for a refused Rename", async () => {
    await rename("a", "a", ["a"]);
    await rename("a", undefined, ["a"]);
    await expect(renamingRow("a", () => ["a"], Promise.reject(new Error("409")))).rejects.toThrow("409");
    await renamesAnswered();
    expect(keysOf("a")).toEqual({ a: "a" });
  });
});
