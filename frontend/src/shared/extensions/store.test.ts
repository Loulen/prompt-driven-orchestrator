import { afterEach, describe, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import { hostReactMajor } from "./shared";
import { bundleUrlOf, resetExtensions, setBundleLoader, useExtensionsStore } from "./store";

const ENTRY = {
  id: "test",
  name: "Test",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/test/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions: [],
    commands: [],
    locations: [],
  },
} as unknown as ExtensionEntry;

afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
});

describe("the extensions store", () => {
  it("a load started before a reset neither imports with the next loader nor writes into the reset store", async () => {
    let answer: (r: Response) => void = () => {};
    vi.stubGlobal("fetch", vi.fn(() => new Promise<Response>((resolve) => (answer = resolve))));
    const first = vi.fn(async () => ({ A: "first" }));
    setBundleLoader(first);
    const stale = useExtensionsStore.getState().load();

    resetExtensions();
    const next = vi.fn(async () => ({ A: "next" }));
    setBundleLoader(next);
    answer(new Response(JSON.stringify([ENTRY]), { status: 200, headers: { "Content-Type": "application/json" } }));
    await stale;

    expect(first).not.toHaveBeenCalled();
    expect(next).not.toHaveBeenCalled();
    expect(useExtensionsStore.getState()).toMatchObject({ extensions: [], started: false, loaded: false });
  });

  it("keeps a load that no reset overtook", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify([ENTRY]), { status: 200 })));
    setBundleLoader(async () => ({}));
    await useExtensionsStore.getState().load();
    expect(useExtensionsStore.getState().extensions.map((e) => [e.entry.id, e.status])).toEqual([["test", "ready"]]);
  });

  it("reload loads a new extension, drops one that left and keeps the others as they are", async () => {
    const other = { ...ENTRY, id: "other", name: "Other" } as ExtensionEntry;
    let entries = [ENTRY];
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(entries), { status: 200 })));
    const loader = vi.fn(async () => ({}));
    setBundleLoader(loader);
    await useExtensionsStore.getState().load();
    const kept = useExtensionsStore.getState().extensions[0];

    entries = [ENTRY, other];
    await useExtensionsStore.getState().reload();
    const added = useExtensionsStore.getState().extensions;
    expect(added.map((e) => e.entry.id)).toEqual(["test", "other"]);
    expect(added[0]).toBe(kept);
    expect(loader).toHaveBeenCalledTimes(2);

    entries = [other];
    await useExtensionsStore.getState().reload();
    expect(useExtensionsStore.getState().extensions.map((e) => e.entry.id)).toEqual(["other"]);
  });

  it("names the version in the URL the real import uses, so an updated extension is imported afresh", () => {
    expect(bundleUrlOf("/ext/test/ui.js", "2.0.0")).toBe("/ext/test/ui.js?v=2.0.0");
    expect(bundleUrlOf("/ext/test/ui.js?x=1", "2.0.0")).toBe("/ext/test/ui.js?x=1&v=2.0.0");
  });

  it("reload imports the bundle again when an extension changed version", async () => {
    let entries = [ENTRY];
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(entries), { status: 200 })));
    const loader = vi.fn(async (_url: string, version: string) => ({ version }));
    setBundleLoader(loader);
    await useExtensionsStore.getState().load();

    entries = [{ ...ENTRY, version: "2.0.0" } as ExtensionEntry];
    await useExtensionsStore.getState().reload();

    expect(loader.mock.calls.map(([, version]) => version)).toEqual(["1.0.0", "2.0.0"]);
    expect(useExtensionsStore.getState().extensions[0].module).toEqual({ version: "2.0.0" });
  });

  it("reload keeps what is shown when the daemon does not answer", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify([ENTRY]), { status: 200 })));
    setBundleLoader(async () => ({}));
    await useExtensionsStore.getState().load();
    vi.stubGlobal("fetch", vi.fn(async () => new Response("no", { status: 500 })));
    await useExtensionsStore.getState().reload();
    expect(useExtensionsStore.getState().extensions.map((e) => e.entry.id)).toEqual(["test"]);
  });
});
