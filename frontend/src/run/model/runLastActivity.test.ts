import { describe, expect, it } from "vitest";
import { lastActivityOf, runLastActivity } from "./runLastActivity";
import type { NodeState } from "../../shared/generated/NodeState";

const node = (over: Partial<NodeState>) => ({ started_at: null, completed_at: null, ...over }) as NodeState;

describe("runLastActivity — when a Run last moved (CORE-378)", () => {
  it("is the latest start or end of the Run, its nodes and their iterations", () => {
    expect(
      runLastActivity({
        started_at: "2026-11-30T10:00:00Z",
        completed_at: null,
        nodes: {
          a: node({ started_at: "2026-11-30T10:01:00Z", completed_at: "2026-11-30T10:05:00Z" }),
          b: node({
            started_at: "2026-11-30T10:06:00Z",
            iterations: [{ iter: 1, status: "completed", started_at: "2026-11-30T10:06:00Z", completed_at: "2026-11-30T10:09:30Z" }],
          }),
        },
      }),
    ).toBe("2026-11-30T10:09:30Z");
  });

  it("is the Run's end once it is later than any node's", () => {
    expect(
      runLastActivity({ started_at: "2026-11-30T10:00:00Z", completed_at: "2026-11-30T11:00:00Z", nodes: {} }),
    ).toBe("2026-11-30T11:00:00Z");
  });

  it("is null for a Run that never started", () => {
    expect(runLastActivity({ started_at: null, completed_at: null, nodes: { a: node({}) } })).toBeNull();
  });
});

describe("lastActivityOf — the date of a Run's row (CORE-378)", () => {
  it("is its last activity, else its end, else its start", () => {
    expect(lastActivityOf({ last_activity_at: "c", completed_at: "b", started_at: "a" })).toBe("c");
    expect(lastActivityOf({ completed_at: "b", started_at: "a" })).toBe("b");
    expect(lastActivityOf({ started_at: "a" })).toBe("a");
    expect(lastActivityOf({ started_at: null })).toBeNull();
  });
});
