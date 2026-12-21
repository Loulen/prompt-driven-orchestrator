import { describe, expect, it } from "vitest";
import {
  DIALOG_LEAD,
  refusedOutcome,
  sendsReply,
  pickedReply,
  proposedAnswers,
  replyAwaited,
  replyOffered,
  replyStatus,
  sendPickedLabel,
} from "./reply";

describe("replyOffered", () => {
  const base = { node: { iter: 2 }, iter: 2, live: true, isScript: false };

  it("is offered on the current iteration while its session lives", () => {
    expect(replyOffered(base)).toBe(true);
  });

  it("is never offered on an ended or archived session, an older iteration or a script node", () => {
    expect(replyOffered({ ...base, live: false })).toBe(false);
    expect(replyOffered({ ...base, iter: 1 })).toBe(false);
    expect(replyOffered({ ...base, isScript: true })).toBe(false);
  });
});

describe("replyAwaited", () => {
  const since = "2026-11-30T10:00:00Z";
  it("is a declared wait or a turn end", () => {
    expect(replyAwaited({ status: "awaiting_user", awaiting: { cause: "declared", since } })).toBe(true);
    expect(replyAwaited({ status: "awaiting_user", awaiting: { cause: "turn_ended", since } })).toBe(true);
  });
  it("is not a completion to approve, a child's wait, nor a running node", () => {
    expect(replyAwaited({ status: "awaiting_user", awaiting: { cause: "completion_not_released", since } })).toBe(false);
    expect(replyAwaited({ status: "awaiting_user", awaiting: { cause: "child_awaiting", since } })).toBe(false);
    expect(replyAwaited({ status: "running" })).toBe(false);
  });
});

describe("replyStatus (CORE-488)", () => {
  it("says nothing once sent, its bubble is the receipt; a refusal says the text is kept", () => {
    expect(replyStatus({ kind: "idle" })).toBe("");
    expect(replyStatus({ kind: "refused", message: "node worker iter 1 has no live session; nothing sent" })).toBe(
      "Not sent: node worker iter 1 has no live session; nothing sent. Your text is kept.",
    );
  });
});

describe("a dialog of the harness on screen (CORE-630)", () => {
  it("is told by the route's reason, any other refusal says the daemon's words", () => {
    expect(refusedOutcome({ error: "harness_dialog_on_screen", message: "…" }, "…")).toEqual({ kind: "dialog" });
    expect(refusedOutcome({ error: "node_session_not_live" }, "no live session")).toEqual({
      kind: "refused",
      message: "no live session",
    });
    expect(refusedOutcome(undefined, "offline")).toEqual({ kind: "refused", message: "offline" });
  });

  it("says nothing was sent, where to answer, and that the text is kept", () => {
    expect(DIALOG_LEAD).toBe("Not sent: the agent's terminal shows a dialog.");
    expect(replyStatus({ kind: "dialog" })).toBe(
      "Not sent: the agent's terminal shows a dialog. A permission request waits there: answer it in the terminal, then send again. Your text is kept.",
    );
  });
});

describe("proposedAnswers (CORE-367)", () => {
  const since = "2026-11-30T10:00:00Z";
  it("offers the options of a declared wait, single or multiple", () => {
    expect(
      proposedAnswers({ status: "awaiting_user", awaiting: { cause: "declared", since, options: ["a", "b"] } }),
    ).toEqual({ options: ["a", "b"], multi: false, since });
    expect(
      proposedAnswers({
        status: "awaiting_user",
        awaiting: { cause: "declared", since, options: ["a"], multi: true },
      }),
    ).toEqual({ options: ["a"], multi: true, since });
  });

  it("offers nothing without options, on another cause or once the wait is lifted", () => {
    expect(proposedAnswers({ status: "awaiting_user", awaiting: { cause: "declared", since } })).toBeNull();
    expect(
      proposedAnswers({ status: "awaiting_user", awaiting: { cause: "turn_ended", since, options: ["a"] } }),
    ).toBeNull();
    expect(proposedAnswers({ status: "running", awaiting: { cause: "declared", since, options: ["a"] } })).toBeNull();
  });
});

describe("pickedReply / sendPickedLabel", () => {
  it("joins the picks in the order proposed", () => {
    expect(pickedReply(["a", "b", "c"], new Set(["c", "a"]))).toBe("a, c");
    expect(pickedReply(["a"], new Set(["gone"]))).toBe("");
  });

  it("counts the picks on the button", () => {
    expect(sendPickedLabel(0)).toBe("Send selection");
    expect(sendPickedLabel(2)).toBe("Send 2 selected");
  });
});

describe("sendsReply (CORE-482, CORE-488)", () => {
  const k = (over: Partial<Parameters<typeof sendsReply>[0]> = {}) => ({
    key: "Enter",
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    isComposing: false,
    ...over,
  });
  it("sends on Enter in every Réponse box, breaks the line on Shift+Enter", () => {
    expect(sendsReply(k())).toBe(true);
    expect(sendsReply(k({ shiftKey: true }))).toBe(false);
  });
  it("sends on Ctrl/⌘+Enter too", () => {
    expect(sendsReply(k({ ctrlKey: true }))).toBe(true);
    expect(sendsReply(k({ metaKey: true }))).toBe(true);
  });
  it("sends nothing while an input method composes, nor on another key", () => {
    expect(sendsReply(k({ isComposing: true }))).toBe(false);
    expect(sendsReply(k({ key: "a" }))).toBe(false);
  });
});
