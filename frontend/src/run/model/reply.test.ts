import { describe, expect, it } from "vitest";
import {
  sendsReply,
  pickedReply,
  proposedAnswers,
  REPLY_SENT,
  REPLY_SENT_SPECTATOR,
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

describe("replyStatus", () => {
  it("says nothing until sent, then where the message went", () => {
    expect(replyStatus({ kind: "idle" })).toBe("");
    expect(replyStatus({ kind: "sent", pilotElsewhere: false })).toBe(REPLY_SENT);
    expect(replyStatus({ kind: "sent", pilotElsewhere: true })).toBe(REPLY_SENT_SPECTATOR);
    expect(replyStatus({ kind: "refused", message: "node worker iter 1 has no live session; nothing sent" })).toBe(
      "node worker iter 1 has no live session; nothing sent",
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

describe("sendsReply (CORE-482)", () => {
  const k = (over: Partial<Parameters<typeof sendsReply>[0]> = {}) => ({
    key: "Enter",
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    isComposing: false,
    ...over,
  });
  it("sends on Enter in the Mode Chat's line, breaks the line on Shift+Enter", () => {
    expect(sendsReply(k(), true)).toBe(true);
    expect(sendsReply(k({ shiftKey: true }), true)).toBe(false);
  });
  it("keeps Enter a line break elsewhere, Ctrl/⌘+Enter sending everywhere", () => {
    expect(sendsReply(k(), false)).toBe(false);
    expect(sendsReply(k({ ctrlKey: true }), false)).toBe(true);
    expect(sendsReply(k({ metaKey: true }), true)).toBe(true);
  });
  it("sends nothing while an input method composes, nor on another key", () => {
    expect(sendsReply(k({ isComposing: true }), true)).toBe(false);
    expect(sendsReply(k({ key: "a" }), true)).toBe(false);
  });
});
