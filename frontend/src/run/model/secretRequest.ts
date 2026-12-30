/**
 * The secrets a node's agent requests (CONTEXT.md « Secret confié »), as its
 * panel and its thread show them: a card with a masked field while it waits,
 * then what became of it. Pure: a name, never a value.
 */

import type { NodeState } from "../../shared/generated/NodeState";
import type { SecretRequest } from "../../shared/generated/SecretRequest";
import type { ThreadItem } from "./conversation";

/** Why « Give it to the Run » is greyed while the field is empty. */
export const SECRET_EMPTY_REASON = "Paste the value first";

/** The iteration `iter` of `node` waits for `request`: its card takes the value. */
export function requestAwaits(
  node: Pick<NodeState, "node_id" | "status" | "iter"> | null | undefined,
  request: SecretRequest,
): boolean {
  return (
    request.state === "open" &&
    node?.status === "awaiting_user" &&
    node.node_id === request.node_id &&
    node.iter === request.iter
  );
}

/** What `node` waits for on its current iteration, or `null`. */
export function openRequest(
  node: Pick<NodeState, "node_id" | "status" | "iter"> | null | undefined,
  requests: readonly SecretRequest[] | undefined,
): SecretRequest | null {
  return requests?.find((request) => requestAwaits(node, request)) ?? null;
}

/** Whether the node waits for a secret: its wait says so. */
export function awaitsSecret(node: Pick<NodeState, "status" | "awaiting">): boolean {
  return node.status === "awaiting_user" && node.awaiting?.cause === "secret_requested";
}

export interface SecretThreadContext {
  /** The node whose thread it is, and its iteration on screen. */
  node: Pick<NodeState, "node_id" | "status" | "iter"> | null | undefined;
  nodeId: string;
  iter: number;
  requests: readonly SecretRequest[] | undefined;
  /** The transcript's start is loaded: nothing older is missing above. */
  fromStart: boolean;
}

/**
 * The thread's rows with the cards of the secrets its iteration requested: the
 * one it waits for at the end, a settled one after what was said before it was
 * settled, or left out while the rows of that moment are not loaded.
 */
export function withSecretRows(items: ThreadItem[], ctx: SecretThreadContext): ThreadItem[] {
  const own = (ctx.requests ?? []).filter((r) => r.node_id === ctx.nodeId && r.iter === ctx.iter);
  if (own.length === 0) return items;
  const rows = [...items];
  for (const request of own) {
    if (request.state === "open" && !requestAwaits(ctx.node, request)) continue;
    const at = request.state === "open" ? rows.length : placeOf(rows, request.settled_at, ctx.fromStart);
    if (at === null) continue;
    const index = (rows[at - 1] ?? rows[at])?.index ?? 0;
    rows.splice(at, 0, { kind: "secret", key: `secret-${request.requested_at}`, index, at: request.settled_at, request });
  }
  return rows;
}

/** Where a row written at `settledAt` goes, `null` when the rows around it are not loaded. */
function placeOf(rows: readonly ThreadItem[], settledAt: string | undefined, fromStart: boolean): number | null {
  const settled = Date.parse(settledAt ?? "");
  if (Number.isNaN(settled) || !rows.some((row) => row.at)) return rows.length;
  const before = rows.findLastIndex((row) => !!row.at && Date.parse(row.at) <= settled);
  if (before < 0) return fromStart ? 0 : null;
  return before + 1;
}

/** What a paste puts in the masked field. */
export interface PastedValue {
  value: string;
  /** Its lines, when it has several: a one-line field would join them. */
  lines: number;
}

/**
 * `text` pasted, when it holds several lines (a key file): kept whole, its last
 * newline left out, as `pdo secret set` reads one. `null`: the field takes it.
 */
export function pastedLines(text: string): PastedValue | null {
  const value = text.replace(/\r?\n$/, "");
  const lines = value.split("\n").length;
  return lines > 1 ? { value, lines } : null;
}
