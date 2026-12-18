import { afterEach, describe, expect, it, vi } from "vitest";
import { retryTeardown } from "./commands";
import { fetchArchivedRuns } from "./runs";

afterEach(() => vi.unstubAllGlobals());

describe("the incomplete archives over HTTP (CORE-586)", () => {
  it("retries a teardown with the retry_teardown command", async () => {
    const fetchMock = vi.fn<(url: string, init?: RequestInit) => Promise<Response>>(
      async () => new Response(JSON.stringify({ status: "queued" }), { status: 202 }),
    );
    vi.stubGlobal("fetch", fetchMock);
    await retryTeardown("r 1");
    expect(fetchMock.mock.calls[0][0]).toContain("/runs/r%201/commands");
    expect(JSON.parse(fetchMock.mock.calls[0][1]?.body as string)).toEqual({ kind: "retry_teardown" });
  });

  it("reads how many archived Runs are incomplete from the daemon's header", async () => {
    const headers = { "Content-Type": "application/json", "X-Total-Count": "7", "X-Archive-Incomplete-Count": "2" };
    vi.stubGlobal("fetch", vi.fn(async () => new Response("[]", { status: 200, headers })));
    expect(await fetchArchivedRuns("archived=only&limit=0")).toEqual({ runs: [], total: 7, incomplete: 2 });
  });

  it("counts none from a daemon that does not say", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("[]", { status: 200, headers: { "X-Total-Count": "1" } })));
    expect((await fetchArchivedRuns("archived=only")).incomplete).toBe(0);
  });
});
