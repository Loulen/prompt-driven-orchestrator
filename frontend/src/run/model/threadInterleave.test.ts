import { describe, expect, it } from "vitest";
import type { ThreadItem } from "./conversation";
import { interleave } from "./threadInterleave";

const msg = (key: string, at?: string): ThreadItem => ({
  kind: "message",
  key,
  index: 0,
  from: "agent",
  text: key,
  ...(at ? { at } : {}),
});
const t = (min: number) => `2026-12-07T12:${String(min).padStart(2, "0")}:00Z`;
const shape = (rows: ReturnType<typeof interleave>) =>
  rows.map((r) => (r.kind === "own" ? r.item.key : `${r.nodeId}[${r.items.map((i) => i.key).join(",")}]`));

describe("interleave", () => {
  it("slots another node's rows in at their time, under one label per run", () => {
    const rows = interleave(
      [msg("a1", t(1)), msg("a2", t(5)), msg("a3", t(9))],
      [{ nodeId: "sec", items: [msg("s1", t(6)), msg("s2", t(7))] }],
    );
    expect(shape(rows)).toEqual(["a1", "a2", "sec[s1,s2]", "a3"]);
  });

  it("keeps two nodes apart and in time order", () => {
    const rows = interleave(
      [msg("a1", t(1)), msg("a2", t(9))],
      [
        { nodeId: "x", items: [msg("x1", t(3)), msg("x2", t(7))] },
        { nodeId: "y", items: [msg("y1", t(5))] },
      ],
    );
    expect(shape(rows)).toEqual(["a1", "x[x1]", "y[y1]", "x[x2]", "a2"]);
  });

  it("lets a row without time follow the row before it in its list", () => {
    const rows = interleave([msg("a1", t(1)), msg("a2"), msg("a3", t(9))], [{ nodeId: "x", items: [msg("x1", t(2))] }]);
    expect(shape(rows)).toEqual(["a1", "a2", "x[x1]", "a3"]);
  });

  it("puts another node's rows with no time at all after the current node's", () => {
    const rows = interleave([msg("a1"), msg("a2")], [{ nodeId: "x", items: [msg("x1")] }]);
    expect(shape(rows)).toEqual(["a1", "a2", "x[x1]"]);
  });

  it("keeps the current node's row first on a tie", () => {
    const rows = interleave([msg("a1", t(3))], [{ nodeId: "x", items: [msg("x1", t(3))] }]);
    expect(shape(rows)).toEqual(["a1", "x[x1]"]);
  });
});
