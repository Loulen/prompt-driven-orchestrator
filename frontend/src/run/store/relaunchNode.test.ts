import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../api/nodes", () => ({ retryNode: vi.fn() }));

import { retryNode } from "../api/nodes";
import { resetToasts, useToasts } from "../../shared/ui/toast";
import { relaunchNode } from "./relaunchNode";

const ABSENT =
  "conversation absent from the daemon: its Runner was lost and the transcript mirror holds none of its conversation";

beforeEach(() => {
  resetToasts();
  vi.mocked(retryNode).mockReset();
});

// FP of CORE-528: the banner's Relaunch fell back without saying why.
describe("relaunchNode", () => {
  it("says why the conversation was not resumed", async () => {
    vi.mocked(retryNode).mockResolvedValue({
      ok: true,
      iter: 1,
      invalidated: [],
      mechanism: "restart_with_artifacts",
      reason: ABSENT,
    });
    await relaunchNode("r1", "w");
    expect(retryNode).toHaveBeenCalledExactlyOnceWith("r1", "w", undefined);
    // One line: its cause, the full reason in its tooltip (FP iteration 2:
    // the reason, ~200 characters, was cut short).
    const [shown] = useToasts.getState().toasts;
    expect(shown).toMatchObject({
      kind: "info",
      title: "Conversation not resumed",
      message: "conversation absent from the daemon",
      detail: ABSENT,
    });
  });

  it("shows a reason without a cause whole", async () => {
    vi.mocked(retryNode).mockResolvedValue({ ok: true, iter: 1, invalidated: [], mechanism: "restart_with_artifacts", reason: "starts fresh" });
    await relaunchNode("r1", "w");
    expect(useToasts.getState().toasts[0]).toMatchObject({ message: "starts fresh", detail: "starts fresh" });
  });

  it("says nothing more of a resumed conversation or an ordinary retry", async () => {
    vi.mocked(retryNode).mockResolvedValueOnce({ ok: true, iter: 1, invalidated: [], mechanism: "reattach", reason: null });
    await relaunchNode("r1", "w");
    vi.mocked(retryNode).mockResolvedValueOnce({ ok: true, iter: 2, invalidated: ["b"] });
    await relaunchNode("r1", "w");
    expect(useToasts.getState().toasts).toEqual([]);
  });
});
