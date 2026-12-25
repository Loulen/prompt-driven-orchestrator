import { describe, expect, it } from "vitest";
import type { NodeState } from "../../shared/generated/NodeState";
import type { TranscriptEntry } from "../../shared/generated/TranscriptEntry";
import { harnessName, inputNeeded, inputNeededText, inTerminalOnly } from "./inputNeeded";

type Node = Pick<NodeState, "status" | "awaiting" | "harness">;

const since = "2026-12-08T12:00:00Z";
const waiting = (awaiting: NonNullable<NodeState["awaiting"]>, harness?: string): Node => ({
  status: "awaiting_user",
  awaiting,
  harness,
});
const agentSaid: TranscriptEntry = { kind: "message", index: 4, speaker: "agent", text: "Ship now?" };
const pendingBash: TranscriptEntry = {
  kind: "tool",
  index: 5,
  name: "Bash",
  summary: "npm publish --tag next",
  status: "pending",
};

describe("inputNeeded", () => {
  it("says nothing while the node runs or waits on something else than a person", () => {
    expect(inputNeeded({ status: "running", awaiting: undefined }, agentSaid)).toBeNull();
    expect(inputNeeded(waiting({ cause: "children_pending", since }), agentSaid)).toBeNull();
    expect(inputNeeded(waiting({ cause: "completion_not_released", since }), agentSaid)).toBeNull();
  });

  it("gives a declared wait's question", () => {
    const needed = inputNeeded(waiting({ cause: "declared", since, message: "Ship v2.125.0 now?" }), agentSaid);
    expect(needed).toEqual({ kind: "question", question: "Ship v2.125.0 now?" });
    expect(inputNeededText(needed!, "Reviewer")).toEqual({
      lead: "Reviewer is waiting for your answer",
      detail: "Ship v2.125.0 now?",
    });
    expect(inTerminalOnly(needed!)).toBe(false);
  });

  it("reads a call left pending as a permission only the terminal shows", () => {
    const needed = inputNeeded(waiting({ cause: "declared", since }), pendingBash);
    expect(needed).toEqual({ kind: "permission", action: "Bash: npm publish --tag next" });
    expect(inputNeededText(needed!, "Reviewer")).toEqual({
      lead: "Reviewer asks your permission in its terminal",
      detail: "to run Bash: npm publish --tag next",
    });
    expect(inTerminalOnly(needed!)).toBe(true);
  });

  it("gives a native question's text, answered in the thread", () => {
    const asking: TranscriptEntry = {
      ...pendingBash,
      name: "AskUserQuestion",
      question: {
        questions: [{ header: "Ship", question: "Ship now or wait?", multi_select: false, options: [] }],
      },
    };
    expect(inputNeeded(waiting({ cause: "declared", since }), asking)).toEqual({
      kind: "question",
      question: "Ship now or wait?",
    });
  });

  it("names the harness of a blocking dialog and its summary", () => {
    const needed = inputNeeded(
      waiting(
        {
          cause: "harness_dialog",
          since,
          message: "full text",
          dialog: { id: "managed", title: "Managed settings", hint: "", summary: "trust your organization's managed settings? 1 (yes) or 2 (exit)" },
        },
        "claude",
      ),
      undefined,
    );
    expect(inputNeededText(needed!, "Reviewer")).toEqual({
      lead: "Claude Code is asking you in Reviewer's terminal",
      detail: "trust your organization's managed settings? 1 (yes) or 2 (exit)",
    });
  });

  it("tells a wait with no question, and an agent that asked in its message", () => {
    const silent = inputNeeded(waiting({ cause: "declared", since }), { ...agentSaid, speaker: "prompt" });
    expect(silent).toEqual({ kind: "wait" });
    expect(inputNeededText(silent!, "Reviewer").detail).toBe("without a question: its terminal shows where it stopped");
    expect(inputNeeded(waiting({ cause: "declared", since }), agentSaid)).toEqual({ kind: "question", question: null });
    expect(inputNeeded(waiting({ cause: "turn_ended", since }), agentSaid)).toEqual({ kind: "question", question: null });
  });

  it("names the built-in harnesses as a person knows them", () => {
    expect(harnessName(undefined)).toBe("Claude Code");
    expect(harnessName("copilot")).toBe("Copilot CLI");
    expect(harnessName("my-harness")).toBe("my-harness");
  });

  it("names the secret the agent requested, given in its thread", () => {
    const needed = inputNeeded(waiting({ cause: "secret_requested", since, message: "secret DEMO", secret: "DEMO" }), null);
    expect(needed).toEqual({ kind: "secret", secret: "DEMO" });
    expect(inTerminalOnly(needed!)).toBe(false);
    expect(inputNeededText(needed!, "Tester")).toEqual({
      lead: "Tester asks for a secret",
      detail: "DEMO, given in the card of its thread",
    });
  });

  it("does not guess another node's wait, whose Transcript is not read here", () => {
    const needed = inputNeeded(waiting({ cause: "declared", since }), null);
    expect(needed).toEqual({ kind: "elsewhere" });
    expect(inTerminalOnly(needed!)).toBe(false);
    expect(inputNeededText(needed!, "Builder")).toEqual({ lead: "Builder is waiting for you", detail: "its thread shows what for" });
    // Its declared question is known all the same.
    expect(inputNeeded(waiting({ cause: "declared", since, message: "Which?" }), null)).toEqual({
      kind: "question",
      question: "Which?",
    });
  });
});
