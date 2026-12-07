import { afterEach, describe, expect, it, vi } from "vitest";
import { fetchMarketplace, fetchReadme, installFromSource } from "./marketplace";
import { addSource, refreshSource, refreshSources, removeSource, replaceSourceToken } from "./sources";

function serve(body: unknown, status = 200) {
  const fetchMock = vi.fn(async () => new Response(status === 204 ? null : JSON.stringify(body), { status }));
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function lastCall(fetchMock: ReturnType<typeof serve>) {
  const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
  return { url, method: init?.method ?? "GET", body: init?.body ? JSON.parse(init.body as string) : undefined };
}

afterEach(() => vi.unstubAllGlobals());

describe("the Marketplace api", () => {
  it("reads the listings", async () => {
    const f = serve({ extensions: [{ id: "demo" }] });
    expect(await fetchMarketplace()).toEqual([{ id: "demo" }]);
    expect(lastCall(f).url).toBe("/marketplace");
  });

  it("reads a README by Source and id", async () => {
    const f = serve({ markdown: "# x", own: true, published: 1 });
    await fetchReadme("acme/tools", "demo");
    expect(lastCall(f).url).toBe("/marketplace/readme?source=acme%2Ftools&id=demo");
  });

  it("installs a version with the confirmation", async () => {
    const f = serve({ id: "demo" }, 201);
    await installFromSource("acme/tools", "demo", "0.2.0");
    expect(lastCall(f)).toMatchObject({
      url: "/marketplace/install",
      method: "POST",
      body: { source: "acme/tools", id: "demo", version: "0.2.0", confirmed: true },
    });
  });
});

describe("the Sources api", () => {
  it("adds a public Source without a token and a private one with it", async () => {
    let f = serve({ repo: "acme/tools" }, 201);
    await addSource("acme/tools");
    expect(lastCall(f).body).toEqual({ repo: "acme/tools" });
    f = serve({ repo: "acme/tools" }, 201);
    await addSource("acme/tools", "s3cret");
    expect(lastCall(f).body).toEqual({ repo: "acme/tools", token: "s3cret" });
  });

  it("addresses a Source by one encoded segment, a repository or an address", async () => {
    let f = serve(null, 204);
    await removeSource("acme/tools");
    expect(lastCall(f)).toMatchObject({ url: "/extension-sources/acme%2Ftools", method: "DELETE" });
    f = serve({});
    await replaceSourceToken("acme/tools", "new");
    expect(lastCall(f)).toMatchObject({ url: "/extension-sources/acme%2Ftools/token", method: "PUT", body: { token: "new" } });
    f = serve({});
    await refreshSource("acme/tools");
    expect(lastCall(f).url).toBe("/extension-sources/acme%2Ftools/refresh");
    f = serve({});
    await refreshSource("https://mirror.example.org/pdo/index.json");
    expect(lastCall(f).url).toBe("/extension-sources/https%3A%2F%2Fmirror.example.org%2Fpdo%2Findex.json/refresh");
    f = serve([]);
    await refreshSources();
    expect(lastCall(f)).toMatchObject({ url: "/extension-sources/refresh", method: "POST" });
  });
});
