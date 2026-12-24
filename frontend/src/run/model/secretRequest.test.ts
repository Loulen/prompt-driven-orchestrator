import { describe, expect, it } from "vitest";
import type { SecretRequest } from "../../shared/generated/SecretRequest";
import type { ThreadItem } from "./conversation";
import { awaitsSecret, openRequest, pastedLines, withSecretRows } from "./secretRequest";

const node = { node_id: "tests", status: "awaiting_user", iter: 2 } as const;

function request(over: Partial<SecretRequest> = {}): SecretRequest {
  return { name: "DEMO", node_id: "tests", iter: 2, requested_at: "2026-12-24T10:00:00Z", state: "open", ...over };
}

function said(index: number, at?: string): ThreadItem {
  return { kind: "message", key: `m${index}`, index, from: "agent", text: "…", at };
}

function rows(items: ThreadItem[], requests: SecretRequest[], fromStart = true): string[] {
  return withSecretRows(items, { node, nodeId: "tests", iter: 2, requests, fromStart }).map((row) => row.kind === "secret" ? row.request.state : row.key);
}

describe("openRequest", () => {
  it("is the one the node waits for on its current iteration", () => {
    const open = request();
    expect(openRequest(node, [request({ state: "given" }), open])).toBe(open);
    expect(openRequest(node, [request({ iter: 1 }), request({ node_id: "other" })])).toBeNull();
    expect(openRequest({ ...node, status: "interrupted" }, [open])).toBeNull();
    expect(openRequest(node, undefined)).toBeNull();
  });
});

describe("awaitsSecret", () => {
  it("reads the cause of the wait", () => {
    const wait = (cause: string) => ({ status: "awaiting_user" as const, awaiting: { cause, since: "" } });
    expect(awaitsSecret(wait("secret_requested"))).toBe(true);
    expect(awaitsSecret(wait("declared"))).toBe(false);
    expect(awaitsSecret({ ...wait("secret_requested"), status: "running" })).toBe(false);
  });
});

describe("withSecretRows", () => {
  const thread = [said(1, "2026-12-24T09:59:00Z"), said(2), said(3, "2026-12-24T10:05:00Z")];

  it("puts the open request at the end, a settled one where it was settled", () => {
    const given = request({ state: "given", settled_at: "2026-12-24T10:01:00Z" });
    expect(rows(thread, [given, request()])).toEqual(["m1", "given", "m2", "m3", "open"]);
  });

  it("leaves out another node's, another iteration's, and one nobody waits for any more", () => {
    expect(rows(thread, [request({ node_id: "other" }), request({ iter: 1 })])).toEqual(["m1", "m2", "m3"]);
    const lost = { ...node, status: "interrupted" as const };
    expect(withSecretRows(thread, { node: lost, nodeId: "tests", iter: 2, requests: [request()], fromStart: true })).toHaveLength(3);
  });

  it("waits for the older rows before it shows one settled among them", () => {
    const refused = request({ state: "refused", settled_at: "2026-12-24T09:00:00Z" });
    expect(rows(thread, [refused], false)).toEqual(["m1", "m2", "m3"]);
    expect(rows(thread, [refused])).toEqual(["refused", "m1", "m2", "m3"]);
  });

  it("closes the thread when the harness dates nothing", () => {
    expect(rows([said(1)], [request({ state: "given", settled_at: "2026-12-24T09:00:00Z" })])).toEqual(["m1", "given"]);
  });
});

describe("pastedLines", () => {
  it("keeps a value of several lines whole, its last newline left out", () => {
    expect(pastedLines("one\ntwo\n")).toEqual({ value: "one\ntwo", lines: 2 });
    expect(pastedLines("one\n")).toBeNull();
    expect(pastedLines("one")).toBeNull();
  });
});
