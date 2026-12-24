import { describe, expect, it } from "vitest";
import { isHeartbeatFrame, isVeiled, sessionCameBack } from "./terminalConnection";

describe("the daemon's beat on a terminal socket", () => {
  it("is the heartbeat frame, nothing else", () => {
    expect(isHeartbeatFrame('{"type":"heartbeat"}')).toBe(true);
    expect(isHeartbeatFrame('{"type":"role","role":"solo"}')).toBe(false);
    expect(isHeartbeatFrame("heartbeat")).toBe(false);
    expect(isHeartbeatFrame("null")).toBe(false);
  });
});

describe("the veil of a terminal", () => {
  it("covers a live terminal whose connection fell, unless its node settled", () => {
    expect(isVeiled("live", true, false)).toBe(true);
    expect(isVeiled("live", false, false)).toBe(false);
    expect(isVeiled("live", true, true)).toBe(false);
    expect(isVeiled("frozen", true, false)).toBe(false);
    expect(isVeiled("probing", true, false)).toBe(false);
  });
});

describe("the node's session coming back", () => {
  const T1 = "2026-12-24T11:49:22.204Z";
  const T2 = "2026-12-24T11:49:28.334Z";
  const mark = (status: string | undefined, startedAt?: string | null) => ({ status, startedAt });

  it("is a live status after one that is not", () => {
    expect(sessionCameBack(mark("interrupted"), mark("running"))).toBe(true);
    expect(sessionCameBack(mark("failed"), mark("running"))).toBe(true);
    expect(sessionCameBack(mark("stopped"), mark("awaiting_user"))).toBe(true);
  });

  it("is not the same session asking, nor a node going down, nor a first status", () => {
    expect(sessionCameBack(mark("running"), mark("awaiting_user"))).toBe(false);
    expect(sessionCameBack(mark("running"), mark("interrupted"))).toBe(false);
    expect(sessionCameBack(mark(undefined), mark("running"))).toBe(false);
  });

  it("is a live session restarted in place: its start changed (CORE-653)", () => {
    expect(sessionCameBack(mark("running", T1), mark("running", T2))).toBe(true);
    expect(sessionCameBack(mark("awaiting_user", T1), mark("running", T2))).toBe(true);
  });

  it("is not a live session keeping its start", () => {
    expect(sessionCameBack(mark("running", T1), mark("running", T1))).toBe(false);
    expect(sessionCameBack(mark("running", T1), mark("awaiting_user", T1))).toBe(false);
    expect(sessionCameBack(mark("awaiting_user", T1), mark("running", T1))).toBe(false);
  });

  it("is not a live session whose start is unknown on either side", () => {
    expect(sessionCameBack(mark("running", null), mark("running", T2))).toBe(false);
    expect(sessionCameBack(mark("running", T1), mark("running", null))).toBe(false);
    expect(sessionCameBack(mark("running"), mark("running", T2))).toBe(false);
    expect(sessionCameBack(mark("running", T1), mark("running"))).toBe(false);
  });

  it("is not a node going down with a new start", () => {
    expect(sessionCameBack(mark("running", T1), mark("interrupted", T2))).toBe(false);
  });
});
