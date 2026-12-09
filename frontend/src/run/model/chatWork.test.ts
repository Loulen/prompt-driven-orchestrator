import { describe, expect, it } from "vitest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import {
  agentWorking,
  chatApproveShown,
  currentAction,
  quietSince,
  liveFileLabel,
  workingSince,
  writtenAt,
} from "./chatWork";

const tool = (
  index: number,
  status: "pending" | "ok" | "error",
  name = "Bash",
  summary = "ls",
): TranscriptEntry => ({ kind: "tool", index, name, summary, status });
const msg = (
  index: number,
  speaker: "agent" | "prompt",
  at?: string,
): TranscriptEntry => ({ kind: "message", index, speaker, text: "x", at });

describe("agentWorking", () => {
  it("is true on the live iteration of a running node only", () => {
    const n = { status: "running" as const, iter: 2 };
    expect(agentWorking(n, 2, true)).toBe(true);
    expect(agentWorking(n, 1, true)).toBe(false);
    expect(agentWorking(n, 2, false)).toBe(false);
    expect(agentWorking({ status: "awaiting_user", iter: 2 }, 2, true)).toBe(false);
  });
});

describe("quietSince", () => {
  const AT = "2026-12-09T10:00:00Z";
  const now = Date.parse(AT);
  it("is the time of the agent's last message once it stayed quiet 30 s", () => {
    expect(quietSince(msg(1, "agent", AT), now + 30_000)).toBe(AT);
    expect(quietSince(msg(1, "agent", AT), now + 29_000)).toBeNull();
  });
  it("is null after a person's message, during a call, or without a time", () => {
    expect(quietSince(msg(1, "prompt", AT), now + 60_000)).toBeNull();
    expect(quietSince(tool(1, "pending"), now + 60_000)).toBeNull();
    expect(quietSince(tool(1, "ok"), now + 60_000)).toBeNull();
    expect(quietSince(msg(1, "agent"), now + 60_000)).toBeNull();
    expect(quietSince(undefined, now)).toBeNull();
  });
});

describe("currentAction", () => {
  it("names the latest tool call still pending", () => {
    expect(currentAction([tool(1, "ok"), tool(2, "pending", "Read", "a.md")])).toEqual({
      name: "Read",
      summary: "a.md",
    });
  });
  it("is null when nothing is pending", () => {
    expect(currentAction([tool(1, "ok"), msg(2, "agent")])).toBeNull();
    expect(currentAction([])).toBeNull();
  });
});

describe("workingSince", () => {
  it("is the latest person's message, else the fallback", () => {
    const entries = [
      msg(0, "prompt", "2026-01-01T00:00:00Z"),
      msg(1, "agent", "2026-01-01T00:01:00Z"),
      msg(2, "prompt", "2026-01-01T00:02:00Z"),
      tool(3, "pending"),
    ];
    expect(workingSince(entries, "2026-01-01T00:00:00Z")).toBe("2026-01-01T00:02:00Z");
    expect(workingSince([tool(1, "ok")], "fb")).toBe("fb");
    expect(workingSince([msg(0, "prompt")], null)).toBeNull();
  });
});

describe("chatApproveShown", () => {
  it("offers Approve on an interactive iteration only", () => {
    expect(chatApproveShown({ interactive: true })).toBe(true);
    expect(chatApproveShown({ interactive: false })).toBe(false);
    expect(chatApproveShown(undefined)).toBe(false);
  });
});

describe("the file and time of a live artifact (CORE-482)", () => {
  it("names the file from its live/ folder on, else by its name", () => {
    expect(liveFileLabel("planner/iter-1/live/costs.md")).toBe("live/costs.md");
    expect(liveFileLabel("live/costs.md")).toBe("live/costs.md");
    expect(liveFileLabel("planner/alive/costs.md")).toBe("costs.md");
    expect(liveFileLabel("costs.md")).toBe("costs.md");
  });
  it("says the time of the write in hours and minutes, nothing when unknown", () => {
    const at = new Date(2026, 11, 7, 9, 5).toISOString();
    expect(writtenAt(at)).toBe("09:05");
    expect(writtenAt(null)).toBeNull();
    expect(writtenAt("not a date")).toBeNull();
  });
});
