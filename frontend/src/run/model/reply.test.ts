import { describe, expect, it } from "vitest";
import {
  REPLY_HINT,
  REPLY_SENT,
  REPLY_SENT_SPECTATOR,
  replyAwaited,
  replyOffered,
  replyStatus,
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
  it("hints, then says where the message went", () => {
    expect(replyStatus({ kind: "idle" })).toBe(REPLY_HINT);
    expect(replyStatus({ kind: "sent", pilotElsewhere: false })).toBe(REPLY_SENT);
    expect(replyStatus({ kind: "sent", pilotElsewhere: true })).toBe(REPLY_SENT_SPECTATOR);
    expect(replyStatus({ kind: "refused", message: "node worker iter 1 has no live session; nothing sent" })).toBe(
      "node worker iter 1 has no live session; nothing sent",
    );
  });
});
