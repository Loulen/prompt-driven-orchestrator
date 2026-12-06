import { describe, expect, it } from "vitest";
import type { RunState } from "../../shared/generated/RunState";
import {
  chatNodeOf,
  liveSessionNodes,
  NODE_TONES,
  nodeTone,
  parallelNodes,
  replyRecipient,
} from "./chatNode";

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

type Spec = { status: string; interactive?: boolean; at?: number; type?: string };
const multi = (nodes: Record<string, Spec>, status = "running") =>
  ({
    status,
    node_defs: Object.keys(nodes).map((id) => ({
      id,
      name: id.toUpperCase(),
      node_type: nodes[id].type ?? "agent",
    })),
    nodes: Object.fromEntries(
      Object.entries(nodes).map(([id, n]) => [
        id,
        {
          node_id: id,
          status: n.status,
          iter: 1,
          started_at: new Date(1_000_000 + (n.at ?? 0)).toISOString(),
          iterations: [{ iter: 1, interactive: n.interactive ?? false }],
        },
      ]),
    ),
  }) as unknown as RunState;

describe("chatNodeOf with several active nodes", () => {
  it("prefers the most recent running interactive node", () => {
    const r = multi({
      a: { status: "running", interactive: true, at: 1 },
      b: { status: "running", interactive: false, at: 9 },
      c: { status: "running", interactive: true, at: 5 },
    });
    expect(chatNodeOf(r, null)).toBe("c");
  });

  it("takes the most recent awaiting_user interactive node when none runs", () => {
    const r = multi({
      a: { status: "awaiting_user", interactive: true, at: 1 },
      b: { status: "awaiting_user", interactive: true, at: 4 },
      c: { status: "running", interactive: false, at: 9 },
    });
    expect(chatNodeOf(r, null)).toBe("b");
  });

  it("an explicit address wins over the heuristic", () => {
    const r = multi({
      a: { status: "running", interactive: true },
      b: { status: "running" },
    });
    expect(chatNodeOf(r, "b")).toBe("b");
  });
});

describe("liveSessionNodes / parallelNodes", () => {
  const r = multi({
    a: { status: "running", interactive: true },
    b: { status: "running" },
    c: { status: "completed" },
    d: { status: "awaiting_user", interactive: true },
    s: { status: "running", type: "script" },
  });

  it("lists the agents with a live session, in pipeline order", () => {
    expect(liveSessionNodes(r).map((n) => n.id)).toEqual(["a", "b", "d"]);
    expect(liveSessionNodes(r)[1].name).toBe("B");
  });

  it("lists none for an archived Run", () => {
    expect(liveSessionNodes(multi({ a: { status: "running" } }, "archived"))).toEqual([]);
  });

  it("keeps the live non-interactive nodes other than the current one", () => {
    expect(parallelNodes(r, "a").map((n) => n.id)).toEqual(["b"]);
    expect(parallelNodes(r, "b")).toEqual([]);
  });
});

describe("replyRecipient", () => {
  const rec = [{ id: "a", name: "A" }, { id: "b", name: "B" }];
  it("is the chosen node while its session lives", () => {
    expect(replyRecipient(rec, "a", "b")).toBe("b");
  });
  it("defaults to the current node", () => {
    expect(replyRecipient(rec, "b", null)).toBe("b");
  });
  it("falls back when the chosen node ended, then to the first live one", () => {
    expect(replyRecipient(rec, "a", "gone")).toBe("a");
    expect(replyRecipient(rec, "done", "gone")).toBe("a");
    expect(replyRecipient([], "a", null)).toBeNull();
  });
});

describe("nodeTone", () => {
  it("cycles through the tones by place in the pipeline", () => {
    const r = multi({ a: { status: "running" }, b: { status: "running" } });
    expect(nodeTone(r, "a")).toBe(0);
    expect(nodeTone(r, "b")).toBe(1);
    expect(nodeTone(r, "ghost")).toBe(0);
    expect(NODE_TONES).toBe(4);
  });
});
