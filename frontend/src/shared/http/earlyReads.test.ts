import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { request } from "./client";

const answer = (body: unknown, status = 200) => Promise.resolve(new Response(JSON.stringify(body), { status }));

beforeEach(() => vi.stubGlobal("fetch", vi.fn(() => answer(["asked"]))));
afterEach(() => {
  delete window.__earlyReads;
  vi.unstubAllGlobals();
});

describe("the reads the page started before its code", () => {
  it("serve the first call for them, once", async () => {
    window.__earlyReads = { at: Date.now(), byPath: { "/runs": answer(["early"]) } };
    expect(await request("GET", "/runs")).toEqual(["early"]);
    expect(fetch).not.toHaveBeenCalled();
    expect(await request("GET", "/runs")).toEqual(["asked"]);
  });

  it("serve neither another path, a query nor another method", async () => {
    window.__earlyReads = { at: Date.now(), byPath: { "/runs": answer(["early"]) } };
    expect(await request("GET", "/runs/r1")).toEqual(["asked"]);
    expect(await request("GET", "/runs", { query: { limit: 1 } })).toEqual(["asked"]);
    expect(await request("POST", "/runs", { silent: true })).toEqual(["asked"]);
    expect(await request("GET", "/runs")).toEqual(["early"]);
  });

  it("are asked again when the page took long to start", async () => {
    window.__earlyReads = { at: Date.now() - 60_000, byPath: { "/runs": answer(["early"]) } };
    expect(await request("GET", "/runs")).toEqual(["asked"]);
  });

  it("carry a refusal like any other answer", async () => {
    window.__earlyReads = { at: Date.now(), byPath: { "/runs": answer({ error: "no" }, 500) } };
    await expect(request("GET", "/runs")).rejects.toMatchObject({ status: 500 });
  });
});
