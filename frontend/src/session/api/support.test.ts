import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const showToast = vi.hoisted(() => vi.fn());
vi.mock("../../shared/ui/toast", () => ({ showToast }));

import { askSupportAgent, openSupportAgent, resumeSupportAgent } from "./support";

const refusedWith = (body: unknown) =>
  vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(JSON.stringify(body), { status: 409 })));

beforeEach(() => showToast.mockClear());
afterEach(() => vi.unstubAllGlobals());

describe("the refusals the support agent's own windows say", () => {
  it("a question that was not sent is not toasted as well", async () => {
    refusedWith({ error: "support_agent_not_reading", message: "it reads nothing now" });
    await expect(askSupportAgent("how many?")).rejects.toThrow("it reads nothing now");
    expect(showToast).not.toHaveBeenCalled();
  });

  it("nor an opening no Runner takes; any other failure is", async () => {
    const choice = { mode: "profile", profile_id: "default" } as const;
    refusedWith({ error: "support_agent_refused", message: "no Runner", refusal: { code: "x" } });
    await expect(openSupportAgent(choice, "", false)).rejects.toThrow("no Runner");
    expect(showToast).not.toHaveBeenCalled();
    refusedWith({ error: "support_agent_open", message: "one is open" });
    await expect(openSupportAgent(choice, "", false)).rejects.toThrow("one is open");
    refusedWith({ error: "support_agent_not_resumed", message: "no Runner" });
    await expect(resumeSupportAgent()).rejects.toThrow("no Runner");
    expect(showToast).toHaveBeenCalledTimes(2);
  });
});
