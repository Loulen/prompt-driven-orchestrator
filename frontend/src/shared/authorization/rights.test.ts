import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, settle, Status, type FakeDaemon } from "../../test/daemon";
import { table } from "../../test/table";
import { ApiError, apiErrorMessage, request } from "../http/client";
import { resetToasts, useToasts } from "../ui/toast";
import type { OperationQuestion } from "./api";
import { refusalSentence, toastRefusal } from "./refusal";
import { useListRefusals, useRefusal, useRefusals } from "./useRefusals";

type Asked = { body: { operations: OperationQuestion[] } };
const SENTENCE = "You can't change agent profiles. Ask an administrator.";
const GENERIC = "You don't have the rights to do this.";

let daemon: FakeDaemon;
/** The targets the extension refuses, with its sentence for each. */
let denied: Record<string, string | undefined>;
beforeEach(() => {
  denied = {};
  daemon = fakeDaemon({
    "POST /authorize": ({ body }: Asked) => ({
      decisions: body.operations.map(({ target }) => (target && target in denied ? { decision: "deny", reason: "the test rules refuse it", sentence: denied[target] } : { decision: "allow" })),
    }),
  });
  resetToasts();
});
afterEach(() => {
  Reflect.deleteProperty(document, "visibilityState");
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
const update = (target: string): OperationQuestion => ({ resource: "agent_profile", verb: "update", target });
const comesBack = (how: "focus" | "visibilitychange") => act(async () => void (how === "focus" ? window : document).dispatchEvent(new Event(how)));

it("greys what would be refused, asks again when the person comes back, and never decides by itself", async () => {
  denied = { p1: SENTENCE, p2: undefined, p3: "  " };
  const operations = ["p1", "p2", "p3", "p4"].map(update);
  const { result, rerender } = renderHook(({ ops, active }) => useRefusals(ops, active ? undefined : false), { initialProps: { ops: operations, active: false } });
  await settle();
  await comesBack("focus");
  expect([result.current, daemon.asked()]).toEqual([[undefined, undefined, undefined, undefined], []]); // not on screen: nothing asked

  rerender({ ops: operations, active: true });
  expect(result.current).toEqual([undefined, undefined, undefined, undefined]); // no answer yet
  await settle();
  expect(result.current).toEqual([SENTENCE, GENERIC, GENERIC, undefined]);
  rerender({ ops: [...operations], active: true }); // the same questions: not asked again
  await settle();
  expect(daemon.asked()).toEqual([`POST /authorize ${JSON.stringify({ operations })}`]);

  denied = { p4: SENTENCE };
  await comesBack("focus");
  await settle();
  expect(result.current).toEqual([undefined, undefined, undefined, SENTENCE]);
  daemon.on("POST /authorize", new Status(500));
  await comesBack("visibilitychange");
  await settle();
  expect([result.current, daemon.asked().length]).toEqual([[undefined, undefined, undefined, SENTENCE], 3]); // kept
  Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
  await comesBack("visibilitychange");
  expect(daemon.asked().length).toBe(3);

  rerender({ ops: [], active: true });
  await settle();
  expect([result.current, daemon.asked().length]).toEqual([[], 3]);
});

it("does not take the answer about one Operation for another's", async () => {
  const [first, second] = [later({ decisions: [{ decision: "deny", reason: "", sentence: "first" }] }), later({ decisions: [{ decision: "deny", reason: "", sentence: "second" }] })];
  daemon.on("POST /authorize", ({ body }: Asked) => (body.operations[0].target === "p1" ? first : second).answer());
  const { result, rerender } = renderHook(({ target }) => useRefusal(update(target)), { initialProps: { target: "p1" } });
  await settle();
  rerender({ target: "p2" });
  await settle();
  second.release();
  await settle();
  expect(result.current).toBe("second");
  first.release();
  await settle();
  expect(result.current).toBe("second");
});

it("asks about a whole list at once, 500 Operations by question at most", async () => {
  denied = { "new": "no new one", "u-3": "not this one", "d-3": "nor away", "d-299": "nor the last" };
  const items = Array.from({ length: 300 }, (_, i) => String(i));
  const perItem = (id: string): OperationQuestion[] => [update(`u-${id}`), { resource: "agent_profile", verb: "delete", target: `d-${id}` }];
  const keyOf = (id: string) => id;
  const global = [update("new")];
  const { result } = renderHook(() => useListRefusals(items, keyOf, perItem, global));
  await settle();
  const { of } = result.current;
  expect([result.current.global, of("2"), of("3"), of("299"), of("gone")]).toEqual([["no new one"], [undefined, undefined], ["not this one", "nor away"], [undefined, "nor the last"], []]);
  expect(daemon.asked().map((line) => JSON.parse(line.slice(16)).operations.length)).toEqual([500, 101]);
});

it("says a refusal once, in the words of the extension, and leaves any other failure to its caller", async () => {
  const body = { error: "operation_refused", message: "operation refused: rules", reason: "rules", sentence: SENTENCE };
  const failure = (status: number, said: object) => new ApiError(apiErrorMessage(said, "refused"), { status, body: said });
  table<unknown, [string | null, string[]]>({
    refused: [failure(403, body), [SENTENCE, [`error: ${SENTENCE}`]]],
    "refused, no sentence": [failure(403, { ...body, sentence: undefined }), [GENERIC, [`error: ${GENERIC}`]]],
    "refused, a blank sentence": [failure(403, { ...body, sentence: "  " }), [GENERIC, [`error: ${GENERIC}`]]],
    "another 403": [failure(403, { error: "origin", message: "forbidden" }), [null, []]],
    "another status": [failure(409, { ...body }), [null, []]],
    offline: [new Error("offline"), [null, []]],
  }, (error) => {
    resetToasts();
    toastRefusal(error);
    return [refusalSentence(error), useToasts.getState().toasts.map((t) => `${t.kind}: ${t.message}`)];
  });

  // The mutation said it already.
  resetToasts();
  daemon.on("PATCH /x", new Status(403, body));
  await request("PATCH", "/x", { label: "Saving profile" }).catch(toastRefusal);
  expect(useToasts.getState().toasts.map((t) => t.message)).toEqual([SENTENCE]);
});
