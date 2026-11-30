import { describe, expect, it } from "vitest";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import {
  activityLead,
  activityState,
  conversationRefusal,
  needsTerminal,
  shownMode,
  threadItems,
  type ToolEntry,
} from "./conversation";

const msg = (index: number, speaker: "prompt" | "agent", text: string): TranscriptEntry => ({ kind: "message", index, speaker, text });
const tool = (index: number, status: ToolEntry["status"] = "ok", name = "Bash"): ToolEntry => ({
  kind: "tool",
  index,
  name,
  summary: `step ${index}`,
  status,
});

describe("the thread of a Conversation", () => {
  it("folds the prompt into the brief, consecutive calls into one activity, and keeps the order", () => {
    const items = threadItems(
      [msg(0, "prompt", "# PDO Runtime Preamble"), tool(1), tool(2), msg(3, "agent", "Read it."), tool(4), msg(5, "prompt", "Go on")],
      true,
    );
    expect(items.map((i) => i.kind)).toEqual(["brief", "activity", "message", "activity", "message"]);
    expect(items[1]).toMatchObject({ kind: "activity", tools: [{ index: 1 }, { index: 2 }] });
    expect(items[2]).toMatchObject({ from: "agent", text: "Read it." });
    expect(items[4]).toMatchObject({ from: "human", text: "Go on" });
  });

  it("reads a runtime line as PDO's, without its prefix", () => {
    const items = threadItems([msg(0, "prompt", "brief"), msg(1, "prompt", "[pdo-runtime] your output is missing")], true);
    expect(items[1]).toEqual({ kind: "runtime", key: "m1", index: 1, text: "your output is missing" });
  });

  it("names no brief while the transcript's start is not loaded", () => {
    const items = threadItems([msg(40, "prompt", "a person's answer")], false);
    expect(items[0]).toMatchObject({ kind: "message", from: "human" });
  });

  it("spins an activity on its running step, names it, else the latest", () => {
    expect(activityState([tool(1), tool(2, "pending")], true)).toBe("running");
    expect(activityState([tool(1), tool(2, "pending")], false)).toBe("done");
    expect(activityState([tool(1, "error"), tool(2)], false)).toBe("error");
    expect(activityLead([tool(1), tool(2, "pending"), tool(3)]).index).toBe(2);
    expect(activityLead([tool(1), tool(2)]).index).toBe(2);
  });
});

describe("the panel's mode", () => {
  it("refuses the Conversation to a script node and to a harness PDO does not read, saying why", () => {
    expect(conversationRefusal(true, undefined)).toMatch(/script node/);
    expect(conversationRefusal(false, "opencode")).toMatch(/transcript of opencode/);
    expect(conversationRefusal(false, null)).toMatch(/No agent/);
    expect(conversationRefusal(false, undefined)).toBeNull();
  });

  it("shows Terminal when refused, else the panel's own switch, else the Actor's", () => {
    expect(shownMode("conversation", null, "why")).toBe("terminal");
    expect(shownMode("conversation", "terminal", null)).toBe("terminal");
    expect(shownMode("terminal", null, null)).toBe("terminal");
    expect(shownMode("conversation", null, null)).toBe("conversation");
  });
});

describe("Open the terminal", () => {
  const awaiting = (awaitingInfo: { cause: string; message?: string }) => ({
    status: "awaiting_user" as const,
    iter: 2,
    awaiting: { ...awaitingInfo, since: "2026-11-30T10:00:00Z" },
  });

  it("shows while the agent is blocked in a call: a dialog of the TUI", () => {
    expect(needsTerminal(awaiting({ cause: "declared", message: "Pick one" }), 2, tool(9, "pending"))).toBe(true);
  });

  it("shows for a wait that names no question the thread can read", () => {
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, tool(9))).toBe(true);
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, undefined)).toBe(true);
  });

  it("stays away when the question is readable, on another wait, another iteration, or a running node", () => {
    expect(needsTerminal(awaiting({ cause: "declared", message: "Which?" }), 2, tool(9))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "declared" }), 2, msg(9, "agent", "Which one?"))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "completion_not_released" }), 2, tool(9, "pending"))).toBe(false);
    expect(needsTerminal(awaiting({ cause: "declared" }), 1, undefined)).toBe(false);
    expect(needsTerminal({ status: "running", iter: 2 }, 2, tool(9, "pending"))).toBe(false);
  });
});
