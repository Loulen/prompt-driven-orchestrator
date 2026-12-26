/** What extensions bring to the command field (API 0.18): the actions they offer, and the sources that answer what is typed. */
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, settle, Status } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import type { EntityContext, PaletteContext } from "./contract";
import { readResults, usePaletteActions, useSearch, useSearchSources, type SourceState } from "./palette";
import { resetExtensions } from "./store";
import type { BundleModule } from "./store";

let daemon: ReturnType<typeof fakeDaemon>;
beforeEach(() => {
  daemon = fakeDaemon();
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const entity = (kind: string): EntityContext => ({ kind, id: `the ${kind}`, attributes: {} });

it("offers the extensions' own actions, then those of the selection's menu, a refused one with its reason", async () => {
  const gate = later(null);
  const guarded = { operation: { resource: "a/note", verb: "delete" } };
  daemon.on("POST /authorize", async ({ body }: { body: unknown }) => {
    await gate.answer();
    return { decisions: (body as { operations: { verb: unknown }[] }).operations.map(({ verb }) => (verb === "delete" ? { decision: "deny", reason: "x", sentence: "You can't delete notes." } : { decision: "allow" })) };
  });
  const noop = () => {};
  const alpha = [
    at("palette", "action", "new"), at("palette", "action", "delete", guarded), at("palette", "action", "lost"), at("palette", "search", "notes"), at("topbar/end", "action", "bar"), at("run/item/menu", "action", "archive", { operation: { resource: "run", verb: { action: "archive" } } }),
    ...["node/toolbar", "trigger/item/menu", "pipeline/item/menu"].map((location) => at(location, "action", `on ${location}`)),
  ];
  serveExtensions(daemon, [anExtension("a", alpha), anExtension("b", [at("palette", "action", "sync"), at("run/item/menu", "action", "tag", { when: { eq: ["entity.id", "another"] } })])], {
    a: Object.fromEntries(alpha.filter(({ id }) => id !== "lost").map(({ id }) => [id, noop])),
    b: { sync: noop, tag: noop },
  });
  const { result, rerender } = renderHook(({ selected }) => usePaletteActions(selected), { initialProps: { selected: null as EntityContext | null } });
  const offered = () => {
    const say = (action: (typeof result.current.global)[number]) => [action.element.key, action.context.location, (action.context as { entity?: EntityContext }).entity?.id ?? null, action.entity && `on ${action.entity.id}`, action.refused].filter(Boolean).join(" | ");
    return { global: result.current.global.map(say), contextual: result.current.contextual.map(say), selected: (result.current.context.selected as EntityContext | null)?.id ?? null };
  };
  const got: unknown[] = [];
  await settle();
  got.push(["before the rights are known", offered()]);
  gate.release();
  await settle();
  got.push(["once they are", offered()]);
  for (const kind of ["run", "node", "trigger", "pipeline", "skill"]) {
    rerender({ selected: entity(kind) });
    await settle();
    got.push([kind, offered().contextual, offered().selected]);
    // What acts on the selection does not join the general actions.
    expect(offered().global).toEqual(["a:new | palette", "a:delete | palette | You can't delete notes.", "b:sync | palette"]);
  }
  expect(got).toEqual([
    ["before the rights are known", { global: ["a:new | palette", "b:sync | palette"], contextual: [], selected: null }],
    ["once they are", { global: ["a:new | palette", "a:delete | palette | You can't delete notes.", "b:sync | palette"], contextual: [], selected: null }],
    ["run", ["a:archive | run/item/menu | the run | on the run"], "the run"],
    ["node", ["a:on node/toolbar | node/toolbar | the node | on the node"], "the node"],
    ["trigger", ["a:on trigger/item/menu | trigger/item/menu | the trigger | on the trigger"], "the trigger"],
    ["pipeline", ["a:on pipeline/item/menu | pipeline/item/menu | the pipeline | on the pipeline"], "the pipeline"],
    ["skill", [], "the skill"],
  ]);
  expect(daemon.asked(/authorize/)).toEqual([
    "POST /authorize {\"operations\":[{\"resource\":\"a/note\",\"verb\":\"delete\",\"target\":null}]}",
    "POST /authorize {\"operations\":[{\"resource\":\"run\",\"verb\":{\"action\":\"archive\"},\"target\":\"the run\"}]}",
  ]);
});

it("shows a guarded action when its rights cannot be read", async () => {
  daemon.on("POST /authorize", new Status(500));
  serveExtensions(daemon, [anExtension("a", [at("palette", "action", "new", { operation: { resource: "a/note", verb: "create" } })])], { a: { new: () => {} } });
  const { result } = renderHook(() => usePaletteActions(null));
  await settle();
  expect(result.current.global.map((a) => [a.element.key, a.refused])).toEqual([["a:new", undefined]]);
});

const hit = (id: string, title = `result ${id}`) => ({ id, title, link: `#/ext/a/topbar/end/${id}` });

it("keeps the results it can draw: fifty at most, one per id, an avatar with a name", () => {
  const alice = { kind: "identified", namespace: "test", id: "alice" };
  const { results, total } = readResults([...Array.from({ length: 200 }, (_, i) => hit(`${i}`)), hit("0", "twice"), { id: "no title" }, { id: 3, title: "t", link: "l" }, { id: "x", title: "no link" }, null, "a word"]);
  expect([total, results.length, results[0], results[49].id, readResults("a word"), readResults(null)]).toEqual([200, 50, hit("0"), "49", { results: [], total: 0 }, { results: [], total: 0 }]);
  const avatars = [undefined, null, { name: "Alice", actor: alice, avatar_url: "/a.svg" }, { name: "Bob", actor: "bob", avatar_url: 3 }, { name: "Al", actor: { id: "no kind" } }, { actor: alice }, "a word"];
  const drawn = readResults(avatars.map((avatar, i) => ({ ...hit(`${i}`), avatar }))).results;
  expect(drawn.map(({ id, title, link }) => ({ id, title, link }))).toEqual(avatars.map((_, i) => hit(`${i}`)).map(({ id, title, link }) => ({ id, title, link })));
  expect(drawn.map((r) => r.avatar)).toEqual([
    undefined,
    null,
    { name: "Alice", actor: { kind: "identified", namespace: "test", id: "alice" }, avatar_url: "/a.svg" },
    { name: "Bob", actor: null, avatar_url: null },
    { name: "Al", actor: null, avatar_url: null },
    null,
    null,
  ]);
});

const CONTEXT: PaletteContext = { location: "palette", run: null, project: null, selected: null };
async function field(bundle: BundleModule, first = "") {
  serveExtensions(daemon, [anExtension("a", [...Object.keys(bundle).map((id) => at("palette", "search", id)), at("palette", "action", "not a source"), at("palette", "search", "lost")])], { a: bundle });
  const view = renderHook(({ query }) => {
    const sources = useSearchSources(CONTEXT);
    return useSearch(sources, query, CONTEXT);
  }, { initialProps: { query: first } });
  await settle();
  const say = ({ status, results, total, error }: SourceState) => [status, ...results.map((r) => r.title).slice(0, 1), ...(total > 1 ? [`${results.length} of ${total}`] : []), ...(error ? [error] : [])].join(", ");
  const states = () => Object.fromEntries(Object.entries(view.result.current.states).map(([key, state]) => [key, say(state)]));
  return { ...view, states, type: (query: string) => view.rerender({ query }) };
}

it("asks every source once the typing stops, each on its own: at once, late, failed, or given up after five seconds", async () => {
  const { states, type } = await field({
    fast: (query: string) => [hit("1", `fast ${query}`)],
    many: () => Array.from({ length: 200 }, (_, i) => hit(`${i}`)),
    slow: (query: string) => new Promise((resolve) => setTimeout(() => resolve([hit("2", `slow ${query}`)]), 2000)),
    fails: () => Promise.reject(new Error("index unavailable")),
    throws: () => { throw "a word"; },
    hangs: () => new Promise(() => {}),
  });
  type("  sea ");
  const got: unknown[] = [];
  for (const ms of [119, 1, 299, 1, 1700, 2999, 1]) {
    await settle(ms);
    got.push([ms, states()]);
  }
  expect(got).toEqual([
    [119, {}],
    [1, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "waiting", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "waiting" }],
    [299, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "waiting", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "waiting" }],
    [1, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "pending", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "pending" }],
    [1700, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "ok, slow sea", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "pending" }],
    [2999, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "ok, slow sea", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "pending" }],
    [1, { "a:fast": "ok, fast sea", "a:many": "ok, result 0, 50 of 200", "a:slow": "ok, slow sea", "a:fails": "error, index unavailable", "a:throws": "error, a word", "a:hangs": "error, Timed out" }],
  ]);
});

it("an answer to what was typed before never shows, and nothing is asked for an empty field", async () => {
  const asked: { query: string; context: unknown; signal: AbortSignal }[] = [];
  const answers: Record<string, () => void> = {};
  const { states, type, unmount } = await field({ notes: (query: string, context: unknown, signal: AbortSignal) => (asked.push({ query, context, signal }), new Promise((resolve) => (answers[query] = () => resolve([hit("1", query)])))) });
  const got: unknown[] = [];
  const step = async (what: string, act_: () => void) => {
    act(act_);
    await settle(120);
    got.push([what, states(), asked.map(({ query, signal }) => `${query}${signal.aborted ? " (given up)" : ""}`).join(", ")]);
  };
  await step("type a", () => type("a"));
  await step("then ab", () => type("ab"));
  await step("a's answer comes", () => answers.a());
  await step("ab's answer comes", () => answers.ab());
  await step("then abc", () => type("abc"));
  await step("the field is emptied", () => type("  "));
  await step("abc's answer comes", () => answers.abc());
  await step("ab again", () => type("ab"));
  unmount();
  got.push(asked.at(-1)!.signal.aborted);
  expect(got).toEqual([
    ["type a", { "a:notes": "waiting" }, "a"],
    ["then ab", { "a:notes": "waiting" }, "a (given up), ab"],
    ["a's answer comes", { "a:notes": "waiting" }, "a (given up), ab"],
    ["ab's answer comes", { "a:notes": "ok, ab" }, "a (given up), ab"],
    ["then abc", { "a:notes": "waiting" }, "a (given up), ab (given up), abc"],
    ["the field is emptied", {}, "a (given up), ab (given up), abc (given up)"],
    ["abc's answer comes", {}, "a (given up), ab (given up), abc (given up)"],
    ["ab again", { "a:notes": "waiting" }, "a (given up), ab (given up), abc (given up), ab"],
    true,
  ]);
  expect(asked[0].context).toEqual(CONTEXT);
});

it("asks a source that failed again on Retry, the others left as they are", async () => {
  let down = true;
  const fine = vi.fn(() => [hit("1", "fine")]);
  const { states, result } = await field({ flaky: () => (down ? Promise.reject(new Error("down")) : [hit("2", "back")]), fine }, "sea");
  await settle(120);
  const before = states();
  down = false;
  act(() => (result.current.retry("a:flaky"), result.current.retry("a:nobody")));
  await settle();
  expect([before, states(), fine.mock.calls.length]).toEqual([{ "a:flaky": "error, down", "a:fine": "ok, fine" }, { "a:flaky": "ok, back", "a:fine": "ok, fine" }, 1]);
});
