import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../api/commands", () => ({ recoverNode: vi.fn() }));

import { recoverNode as sendRecover } from "../api/commands";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { recoverNode } from "./recoverNode";

const CANNOT = "this harness cannot resume a conversation: its descriptor declares no resume command";

beforeEach(() => {
  resetToasts();
  vi.mocked(sendRecover).mockReset();
});

// CORE-763: a person can tell that the agent starts afresh, always with a cause.
describe("recoverNode", () => {
  it.each(["reattach", "live_session"] as const)("says nothing when the conversation goes on (%s)", async (mechanism) => {
    vi.mocked(sendRecover).mockResolvedValue({ ok: true, mechanism });
    await recoverNode("r1", "w", 2);
    expect(sendRecover).toHaveBeenCalledExactlyOnceWith("r1", "w", 2);
    expect(useToasts.getState().toasts).toEqual([]);
  });

  it("says that a new agent starts, and why", async () => {
    vi.mocked(sendRecover).mockResolvedValue({ ok: true, mechanism: "restart_with_artifacts", reason: CANNOT });
    await recoverNode("r1", "w", 1);
    expect(useToasts.getState().toasts).toMatchObject([
      {
        kind: "info",
        title: "Conversation not resumed",
        message: "A new agent starts: this harness cannot resume a conversation",
        detail: CANNOT,
      },
    ]);
  });

  it("gives a cause of its own when the daemon gives none", async () => {
    vi.mocked(sendRecover).mockResolvedValue({ ok: true, mechanism: "restart_with_artifacts", reason: null });
    await recoverNode("r1", "w", 1);
    expect(useToasts.getState().toasts[0].message).toBe(
      "A new agent starts: no conversation can be resumed for this node",
    );
  });

  it("leaves a refusal to its caller", async () => {
    vi.mocked(sendRecover).mockRejectedValue(new Error("session cap reached"));
    await expect(recoverNode("r1", "w", 1)).rejects.toThrow("session cap reached");
    expect(useToasts.getState().toasts).toEqual([]);
  });
});
