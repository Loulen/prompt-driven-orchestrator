import { describe, expect, it } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import { chatNodeOf } from "./chatNode";

const run = (nodes: Record<string, string>) =>
  ({
    node_defs: Object.keys(nodes).map((id) => ({ id })),
    nodes: Object.fromEntries(
      Object.entries(nodes).map(([id, status]) => [
        id,
        { node_id: id, status },
      ]),
    ),
  }) as unknown as RunState;

describe("chatNodeOf", () => {
  it("is the node the address or a click selected", () => {
    expect(chatNodeOf(run({ a: "completed", b: "running" }), "a")).toBe("a");
  });

  it("keeps a selected node that has no state yet (not started)", () => {
    const r = {
      node_defs: [{ id: "a" }, { id: "w" }],
      nodes: { a: { node_id: "a", status: "running" } },
    } as unknown as RunState;
    expect(chatNodeOf(r, "w")).toBe("w");
  });

  it("falls back to the node that needs a look when the selection is not in the Run", () => {
    expect(
      chatNodeOf(run({ a: "completed", b: "awaiting_user" }), "ghost"),
    ).toBe("b");
    expect(chatNodeOf(run({ a: "completed", b: "running" }), null)).toBe("b");
  });

  it("falls back to the last node that started when none needs a look", () => {
    expect(
      chatNodeOf(run({ a: "completed", b: "completed", c: "pending" }), null),
    ).toBe("b");
  });

  it("is the first node of a Run that has not started", () => {
    expect(chatNodeOf(run({ a: "pending", b: "pending" }), null)).toBe("a");
  });

  it("is null for a Run without a node", () => {
    expect(chatNodeOf(run({}), null)).toBeNull();
  });
});
