import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../shared/http/client";
import { resumeRun, setAsideRun } from "./commands";

afterEach(() => {
  vi.unstubAllGlobals();
});

function captureFetch(status: number, body: unknown) {
  const fn = vi.fn<(url: string, init?: RequestInit) => Promise<unknown>>(async () => ({
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
    text: async () => JSON.stringify(body),
  }));
  vi.stubGlobal("fetch", fn);
  return fn;
}

describe("setting a Run aside", () => {
  it("posts to the Run's set-aside route and hands back what it set aside", async () => {
    const fetchMock = captureFetch(200, { ok: true, nodes: ["grill"], runner_name: "aws-1" });
    await expect(setAsideRun("r 1")).resolves.toEqual({ ok: true, nodes: ["grill"], runner_name: "aws-1" });
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toContain("/runs/r%201/set-aside");
    expect(init?.method).toBe("POST");
    expect(JSON.parse(init?.body as string)).toEqual({});
  });

  it("sends the turn delay when one is given", async () => {
    const fetchMock = captureFetch(200, { ok: true, nodes: [] });
    await setAsideRun("r1", 60);
    expect(JSON.parse(fetchMock.mock.calls[0][1]?.body as string)).toEqual({ turn_delay_secs: 60 });
  });

  it("rejects with the daemon's refusal on a 409", async () => {
    captureFetch(409, { error: "node_working", message: "a node still works", node_id: "grill" });
    await expect(setAsideRun("r1")).rejects.toBeInstanceOf(ApiError);
  });

  it("rejects on an unknown Run", async () => {
    captureFetch(404, { error: "run_not_found", message: "no such run" });
    await expect(setAsideRun("nope")).rejects.toMatchObject({ status: 404 });
  });

  it("asks a Reprise with the Run's resume command", async () => {
    const fetchMock = captureFetch(200, { ok: true, set_aside: { phase: "resuming", runner_name: "aws-1" } });
    await resumeRun("r1");
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toContain("/runs/r1/commands");
    expect(JSON.parse(init?.body as string)).toEqual({ kind: "resume_run" });
  });
});
