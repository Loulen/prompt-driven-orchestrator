import { describe, expect, it } from "vitest";
import type { Node } from "@xyflow/react";
import { keepMeasured } from "./useDrawnNodes";

const SIZE = { width: 208, height: 49 };

function card(id: string, data: Record<string, unknown> = {}, rest: Partial<Node> = {}): Node {
  return {
    id,
    type: "edit",
    position: { x: 0, y: 0 },
    data: { nodeType: "agent", status: "pending", inputs: [], outputs: [{ name: "out" }], ...data },
    ...rest,
  };
}

describe("keepMeasured", () => {
  it("gives a card derived again the size it is drawn at, with its new data and position", () => {
    const next = card("a", { status: "running" }, { position: { x: 30, y: 60 } });
    const [kept] = keepMeasured([next], [card("a", {}, { measured: SIZE })]);
    expect(kept).toEqual({ ...next, measured: SIZE });
  });

  it("copies the measured size only, nothing else React Flow or a gesture put on the drawn card", () => {
    const drawn = card("a", {}, { measured: SIZE, selected: true, dragging: true, width: 300, height: 90, position: { x: 7, y: 7 } });
    const next = card("a");
    expect(keepMeasured([next], [drawn])).toEqual([{ ...next, measured: SIZE }]);
  });

  it("has a card measured again when its handles change", () => {
    const again = (drawn: Record<string, unknown>, next: Record<string, unknown>) =>
      keepMeasured([card("a", next)], [card("a", drawn, { measured: SIZE })])[0].measured;
    // The first output grows the rim, the last one removed takes it away.
    expect(again({ outputs: [] }, { outputs: [{ name: "out" }] })).toBeUndefined();
    expect(again({ outputs: [{ name: "out" }] }, { outputs: [] })).toBeUndefined();
    // A declared input names its handle.
    expect(again({ nodeType: "start", inputs: [{ name: "in" }] }, { nodeType: "start", inputs: [{ name: "brief" }] })).toBeUndefined();
    // The kind decides how the wires land.
    expect(again({ nodeType: "start" }, { nodeType: "agent" })).toBeUndefined();
    // One more output, or another name, moves no handle.
    expect(again({ outputs: [{ name: "out" }] }, { outputs: [{ name: "report" }, { name: "log" }] })).toEqual(SIZE);
  });

  it("leaves a new card unmeasured and drops a card that is gone", () => {
    const result = keepMeasured([card("a"), card("new")], [card("a", {}, { measured: SIZE }), card("gone", {}, { measured: SIZE })]);
    expect(result.map((n) => [n.id, n.measured])).toEqual([
      ["a", SIZE],
      ["new", undefined],
    ]);
  });

  it("leaves a card not measured yet as derived", () => {
    const next = card("a");
    expect(keepMeasured([next], [card("a")])[0]).toBe(next);
  });

  it("keeps the size of a note and of a loop region too", () => {
    const note = (content: string): Node => ({ id: "n", type: "note", position: { x: 0, y: 0 }, data: { noteId: "n", content } });
    const region = (counterText: string): Node => ({ id: "region-r", type: "loopRegion", position: { x: 0, y: 0 }, data: { regionId: "r", counterText } });
    const drawn = [note("before"), region("1/5")].map((n) => ({ ...n, measured: SIZE }));
    expect(keepMeasured([note("after"), region("2/5")], drawn)).toEqual([
      { ...note("after"), measured: SIZE },
      { ...region("2/5"), measured: SIZE },
    ]);
  });
});
