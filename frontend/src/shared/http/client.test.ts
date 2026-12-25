import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, settle, Status, type FakeDaemon } from "../../test/daemon";
import { resetToasts, useToasts } from "../ui/toast";
import { ApiError, request, type RequestOpts } from "./client";
import { beginOperation, errorAlreadyShown, failuresSaidByCaller, resetOperations, trackOperation, useOperationsStore } from "./operations";
import { isRedirectingToSignIn, resetSignInForTests, setSignInReturnLink } from "./signIn";

const bar = () => useOperationsStore.getState().operations.map((o) => `${o.label}${o.visible ? "" : ", not counted yet"}${o.icon ? ` ${o.icon}` : ""}`);
const toasts = () => useToasts.getState().toasts.map((t) => `${t.title ? `${t.title}: ` : ""}${t.message}`);
const outcome = (work: Promise<unknown>) => work.then((value) => value, (e: unknown) => `threw ${(e as ApiError).status ?? ""} ${(e as Error).message}${errorAlreadyShown(e) ? ", already said" : ""}`);

let daemon: FakeDaemon;
beforeEach(() => {
  daemon = fakeDaemon();
  resetOperations();
  resetToasts();
  resetSignInForTests();
});
afterEach(() => {
  delete window.__earlyReads;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("follows a mutation in the status bar until the daemon answers, and says its failure once", async () => {
  /** What the status bar holds while the daemon works, the toasts after, and what the caller gets. */
  const send = async (method: string, opts: RequestOpts, answer: unknown = { ok: true }) => {
    resetToasts();
    const work = later(answer);
    daemon.on(`${method} /x`, work.answer);
    const pending = outcome(request(method, "/x", opts));
    await settle(400);
    const during = bar();
    work.release();
    const got = await pending;
    return [during, toasts(), got instanceof Response ? `the answer ${got.status}, its body still ${JSON.stringify(await got.json())}` : got, bar()];
  };
  const label = "Archiving run";
  const busy = new Status(409, { error: "busy" });
  const refusal = { error: "operation_refused", message: "operation refused: renames are frozen", reason: "renames are frozen" };
  const seen = {
    named: await send("POST", { label, responseMode: "void" }),
    "with no name, a POST": await send("POST", {}),
    "with no name, a PUT": await send("PUT", {}),
    "with no name, a PATCH": await send("PATCH", {}),
    "with no name, a DELETE": await send("DELETE", {}),
    "a read": await send("GET", { label }),
    silent: await send("POST", { silent: true }),
    "outlives the page": await send("DELETE", { keepalive: true, responseMode: "void" }),
    refused: await send("PUT", { label, body: {} }, new Status(400, { error: "invalid pipeline: no start" })),
    "refused with reasons": await send("PUT", { label }, new Status(409, { message: "refused", rejections: [{ reason: "a runs" }, {}, { reason: "b ran" }] })),
    "refused with nothing said": await send("POST", { label }, new Status(502)),
    "refused by an extension": await send("PATCH", { label }, new Status(403, { ...refusal, sentence: "You can't rename Projects. Ask an administrator." })),
    "refused by an extension without a sentence": await send("PATCH", { label }, new Status(403, refusal)),
    "the caller says this status": await send("PUT", { label, quietOn: [409] }, busy),
    "the caller says another one": await send("PUT", { label, quietOn: [404] }, busy),
    "the caller says this body": await send("PUT", { label, quietIf: (e) => (e as ApiError).message === "busy" }, busy),
    "raw, refused": await send("POST", { label, responseMode: "raw" }, busy),
    "raw, broken down": await send("DELETE", { label, responseMode: "raw" }, new Status(500, { error: "disk full" })),
  };
  expect(seen).toEqual({
    named: [[label], [], undefined, []],
    "with no name, a POST": [["Saving…"], [], { ok: true }, []],
    "with no name, a PUT": [["Updating…"], [], { ok: true }, []],
    "with no name, a PATCH": [["Updating…"], [], { ok: true }, []],
    "with no name, a DELETE": [["Deleting…"], [], { ok: true }, []],
    "a read": [[], [], { ok: true }, []],
    silent: [[], [], { ok: true }, []],
    "outlives the page": [[], [], undefined, []],
    refused: [[label], ["Archiving run failed: invalid pipeline: no start"], "threw 400 invalid pipeline: no start, already said", []],
    "refused with reasons": [[label], ["Archiving run failed: refused: a runs; b ran"], "threw 409 refused: a runs; b ran, already said", []],
    "refused with nothing said": [[label], ["Archiving run failed: 502"], "threw 502 Archiving run failed: 502, already said", []],
    "refused by an extension": [[label], ["Archiving run failed: You can't rename Projects. Ask an administrator."], "threw 403 You can't rename Projects. Ask an administrator., already said", []],
    "refused by an extension without a sentence": [[label], ["Archiving run failed: You don't have the rights to do this."], "threw 403 You don't have the rights to do this., already said", []],
    "the caller says this status": [[label], [], "threw 409 busy", []],
    "the caller says another one": [[label], ["Archiving run failed: busy"], "threw 409 busy, already said", []],
    "the caller says this body": [[label], [], "threw 409 busy", []],
    "raw, refused": [[label], [], 'the answer 409, its body still {"error":"busy"}', []],
    "raw, broken down": [[label], ["Archiving run failed: disk full"], 'the answer 500, its body still {"error":"disk full"}', []],
  });
});

it("writes the address, the body and who asks, and reads the answer as the caller wants it", async () => {
  const sent: unknown[] = [];
  vi.stubGlobal("fetch", (url: string, { method, headers, body, keepalive, signal }: RequestInit) => {
    // Only an upload is given up after a time of our own.
    expect([url, signal === undefined]).toEqual([url, !(body instanceof FormData)]);
    sent.push([`${method} ${url}`, headers, body instanceof FormData ? [...body.keys()] : body instanceof Blob ? `${body.size} bytes` : body, keepalive]);
    return Promise.resolve(new Response('{"ok":true}'));
  });
  const form = new FormData();
  form.append("name", "nightly");
  const got = [
    await request("GET", "/runs", { query: { q: "a b&c", archived: undefined, limit: 0 } }),
    await request("GET", "/runs?x=1", { query: { page: 2 }, responseMode: "text" }),
    await request("GET", "/runs", { query: { q: undefined } }),
    await request("PUT", "/runs/r1", { body: { name: "é" }, responseMode: "void" }),
    await request("PUT", "/file", { body: new Blob(["text"], { type: "text/markdown" }) }),
    await request("PUT", "/file", { body: new Blob(["raw"]) }),
    await request("POST", "/runs", { body: form }),
    await request("DELETE", "/sessions/s1", { keepalive: true }),
  ];
  expect(got).toEqual([{ ok: true }, '{"ok":true}', { ok: true }, undefined, { ok: true }, { ok: true }, { ok: true }, { ok: true }]);
  const ui = { "X-PDO-Actor": "ui" };
  expect(sent).toEqual([
    ["GET /runs?q=a%20b%26c&limit=0", ui, undefined, undefined],
    ["GET /runs?x=1&page=2", ui, undefined, undefined],
    ["GET /runs", ui, undefined, undefined],
    ["PUT /runs/r1", { ...ui, "Content-Type": "application/json" }, '{"name":"é"}', undefined],
    ["PUT /file", { ...ui, "Content-Type": "text/markdown" }, "4 bytes", undefined],
    ["PUT /file", ui, "3 bytes", undefined],
    ["POST /runs", ui, ["name"], undefined],
    ["DELETE /sessions/s1", ui, undefined, true],
  ]);
});

it("says who cut a request that got no answer, or one that did not come from the daemon, with what was being sent", async () => {
  const upload = (bytes: number) => {
    const form = new FormData();
    form.append("name", "nightly");
    if (bytes) form.append("file", new File([new Uint8Array(bytes)], "a.bin"));
    return { label: "Launching", body: form };
  };
  const cut = (after: number) => () => new Promise((_, reject) => setTimeout(() => reject(new TypeError("Failed to fetch")), after));
  const silent = (init: RequestInit) => new Promise((_, reject) => init.signal!.addEventListener("abort", () => reject(new Error("aborted"))));
  const proxy = (status: number) => () => Promise.resolve(new Response("<html>", { status }));
  const MB = 1024 * 1024;
  const HINT = "On a remote instance, check the reverse proxy body limit (nginx `client_max_body_size`) and `max_attachments_mb` in Settings.";
  const cutAfter = (what: string) => `Upload interrupted after ${what} of attachments to HOST: the network or a proxy in front of the daemon cut the connection (Failed to fetch). ${HINT}`;
  const tooLarge = (what: string) => `413 The server in front of the daemon at HOST refused the request body${what} before it reached the daemon (413). No daemon error came back, so this is the reverse proxy's limit (nginx \`client_max_body_size\`), not \`max_attachments_mb\`: raise it or attach less.`;
  const cases: Record<string, [RequestOpts, (init: RequestInit) => Promise<unknown>, string]> = {
    "nothing at that address": [{ label: "Launching" }, cut(0), "Launching failed: could not reach HOST (Failed to fetch)."],
    "a form without a file, cut": [upload(0), cut(0), "Launching failed: could not reach HOST (Failed to fetch)."],
    "a few bytes, cut at once": [upload(500), cut(0), cutAfter("1s while sending 500 B")],
    "a kilobyte, cut after a while": [upload(1024), cut(3400), cutAfter("3s while sending 1 KB")],
    "a megabyte, cut": [upload(MB), cut(2000), cutAfter("2s while sending 1.0 MB")],
    "a megabyte and a half, no answer": [upload(1.5 * MB), silent, `Upload timed out after 80s: HOST did not answer while 1.5 MB of attachments were being sent. ${HINT}`],
    "a form without a file, no answer": [upload(0), silent, "Launching failed: could not reach HOST (aborted)."],
    "too large for the proxy": [upload(2048), proxy(413), tooLarge(" (2 KB of attachments)")],
    "too large, without a file": [{ label: "Launching", body: {} }, proxy(413), tooLarge("")],
    "the proxy has no daemon behind it": [{ body: {} }, proxy(502), "502 POST /runs failed: 502 (no daemon error body — the reply came from a proxy or another intermediary in front of HOST)."],
  };
  const got: Record<string, unknown> = {};
  for (const [name, [opts, answer]] of Object.entries(cases)) {
    vi.stubGlobal("fetch", (_: string, init: RequestInit) => answer(init));
    const said = outcome(request("POST", "/runs", opts));
    await settle(100_000);
    got[name] = String(await said).replace("threw ", "").replace(", already said", "").replaceAll(location.host, "HOST").trim();
  }
  expect(got).toEqual(Object.fromEntries(Object.entries(cases).map(([name, [, , said]]) => [name, said])));
});

it("keeps the refusal's body on the error, for a program", async () => {
  const body = { error: "operation_refused", reason: "renames are frozen", sentence: "Ask an administrator.", line: 12 };
  daemon.on("PATCH /x", new Status(403, body));
  const error: unknown = await request("PATCH", "/x").catch((e: unknown) => e);
  expect(error).toBeInstanceOf(ApiError);
  expect(error).toMatchObject({ status: 403, line: 12, body });
});

it("counts an operation once it lasted 300 ms, and says a success only past two seconds", async () => {
  const [archive, approve] = [beginOperation("Archiving run"), beginOperation("Approving node")];
  await settle(299);
  expect(bar()).toEqual(["Archiving run, not counted yet", "Approving node, not counted yet"]);
  await settle(1);
  expect(bar()).toEqual(["Archiving run", "Approving node"]);
  archive(new Error("the worktree is locked"));
  archive(new Error("ended twice"));
  expect(bar()).toEqual(["Approving node"]);
  approve();
  expect([bar(), toasts()]).toEqual([[], ["Archiving run failed: the worktree is locked"]]);

  const lasting = async (ms: number, label: string, done?: string) => {
    resetToasts();
    const end = beginOperation(label, { done });
    await settle(ms);
    end();
    return toasts().concat(useToasts.getState().toasts.map((t) => t.kind));
  };
  expect([await lasting(2_000, "Saving pipeline", "Pipeline saved"), await lasting(3_000, "Saving pipeline", "Pipeline saved"), await lasting(2_400, "Syncing prices…")]).toEqual([
    [], ["Pipeline saved (3 s)", "success"], ["Done: Syncing prices (2 s)", "success"],
  ]);
});

it("follows an extension's own mutation, and hands back what it gave", async () => {
  const work = later(42);
  const tracked = trackOperation("Moving note", work.answer, { icon: "/ext/test/icon.svg" });
  await settle(400);
  expect(bar()).toEqual(["Moving note /ext/test/icon.svg"]);
  work.release();
  expect([await tracked, bar(), toasts()]).toEqual([42, [], []]);
  const boom = new Error("the note is locked");
  await expect(trackOperation("Moving note", Promise.reject(boom))).rejects.toBe(boom);
  await expect(trackOperation("Moving note", () => Promise.reject())).rejects.toBeUndefined();
  expect(toasts()).toEqual(["Moving note failed: the note is locked", "Moving note failed: Moving note failed"]);
});

it("leaves the failure to a caller that waits for it and says it itself", async () => {
  const locked = () => Promise.reject(new Error("locked"));
  const archive = () => trackOperation("Archiving run", locked);
  const slow = () => trackOperation("Archiving run", async () => (await settle(2_500), "archived"), { done: "Run archived" });
  const said = async (start: () => unknown) => {
    resetToasts();
    return [await outcome(Promise.resolve(start())), toasts()];
  };
  let left: Promise<unknown>;
  const seen = {
    "waits and says": await said(() => failuresSaidByCaller(archive)),
    "waits for a success": await said(() => failuresSaidByCaller(slow)),
    "waits, then swallows it": await said(() => failuresSaidByCaller(() => archive().catch(() => "swallowed"))),
    "does not wait": await said(() => (failuresSaidByCaller(() => void (left = archive())), left)),
    "started before, by another": await said(() => {
      const before = trackOperation("Saving pipeline", locked);
      void outcome(before);
      return failuresSaidByCaller(archive);
    }),
    "started by what it calls": await said(() => failuresSaidByCaller(() => (failuresSaidByCaller(() => void (left = archive())), left))),
  };
  expect(seen).toEqual({
    "waits and says": ["threw  locked, already said", []],
    "waits for a success": ["archived", ["Run archived (3 s)"]],
    "waits, then swallows it": ["swallowed", ["Archiving run failed: locked"]],
    "does not wait": ["threw  locked, already said", ["Archiving run failed: locked"]],
    "started before, by another": ["threw  locked, already said", ["Saving pipeline failed: locked"]],
    "started by what it calls": ["threw  locked, already said", []],
  });
});

it("takes the answers the page asked for before its code, once and while they are fresh", async () => {
  daemon.on("GET /runs", ["asked"]);
  daemon.on("GET /runs/r1", ["asked"]);
  daemon.on("POST /runs", ["asked"]);
  const early = (ago: number, answer = new Response('["early"]')) => (window.__earlyReads = { at: Date.now() - ago, byPath: { "/runs": Promise.resolve(answer) } });
  early(0);
  const others = [await request("GET", "/runs/r1"), await request("GET", "/runs", { query: { limit: 1 } }), await request("POST", "/runs")];
  expect([...others, await request("GET", "/runs"), await request("GET", "/runs")]).toEqual([["asked"], ["asked"], ["asked"], ["early"], ["asked"]]);
  early(10_000);
  expect(await request("GET", "/runs")).toEqual(["asked"]);
  early(9_999, new Response('{"error":"no"}', { status: 500 }));
  expect(await outcome(request("GET", "/runs"))).toBe("threw 500 no");
});

it("goes to the sign-in page a refusal names, once, to come back where it was", async () => {
  const page = { error: "unauthenticated", redirect: "/ext/test/sign-in" };
  const signIn = async ({ hash = "", link = [], status = 401, body = page }: { hash?: string; link?: (string | null)[]; status?: number; body?: object | null }) => {
    resetSignInForTests();
    const assign = vi.fn();
    vi.stubGlobal("location", { ...window.location, origin: "http://localhost", pathname: "/", search: "?a=1", hash, assign });
    link.forEach(setSignInReturnLink);
    daemon.on("GET /runs", new Status(status, body));
    const both = await Promise.all([request("GET", "/runs"), request("GET", "/runs")].map(outcome));
    expect(both.every((o) => String(o).startsWith(`threw ${status}`))).toBe(true);
    expect(isRedirectingToSignIn()).toBe(assign.mock.calls.length > 0);
    return assign.mock.calls.flat().map((to: string) => decodeURIComponent(to));
  };
  const cases: Record<string, [Parameters<typeof signIn>[0], string[]]> = {
    "from a deep link": [{ hash: "#/runs/r1" }, ["/ext/test/sign-in?next=/?a=1#/runs/r1"]],
    "from the open Run, the address has no link yet": [{ link: ["#/runs/r2"] }, ["/ext/test/sign-in?next=/?a=1#/runs/r2"]],
    "the address wins over the open Run": [{ hash: "#/runs/r1", link: ["#/runs/r2"] }, ["/ext/test/sign-in?next=/?a=1#/runs/r1"]],
    "the Run was closed since": [{ link: ["#/runs/r2", null] }, ["/ext/test/sign-in?next=/?a=1"]],
    "a page with a query and an anchor": [{ body: { ...page, redirect: "/in?x=1#top" } }, ["/in?x=1&next=/?a=1#top"]],
    "no page named": [{ body: { error: "unauthenticated", reason: "a token is required" } }, []],
    "a page that is no address": [{ body: { ...page, redirect: 42 } }, []],
    "an empty page": [{ body: { ...page, redirect: "" } }, []],
    "no word at all": [{ body: null }, []],
    "another refusal": [{ status: 403, body: { ...page, error: "operation_refused" } }, []],
    "not a 401": [{ status: 403 }, []],
  };
  const went: Record<string, string[]> = {};
  for (const [name, [input]] of Object.entries(cases)) went[name] = await signIn(input);
  expect(went).toEqual(Object.fromEntries(Object.entries(cases).map(([name, [, to]]) => [name, to])));
});
