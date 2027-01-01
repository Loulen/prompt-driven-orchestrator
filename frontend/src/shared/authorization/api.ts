/**
 * The question of authorization (CORE-5): would the daemon allow these
 * Operations to the caller? `POST /authorize` answers one decision per
 * Operation, in order, without running any. Without extension, everything is
 * allowed. The UI greys what would be refused, its tooltip saying the
 * refusal's sentence (CORE-205); the daemon still refuses it.
 */

import { GENERIC_REFUSAL, request } from "../http/client";

/** What an Operation does: `read`, `create`, `update`, `delete`, or a named action. */
export type OperationVerb = "read" | "create" | "update" | "delete" | { action: string };

/** An Operation, in its wire form (`pdo_extension_api::Operation`). */
export interface OperationQuestion {
  /** `run`, `project`, `repository`…, or `<extension>/<kind>`. */
  resource: string;
  verb: OperationVerb;
  target?: string | null;
  /** The Projets it is in; omitted, the daemon places it as it would its own. */
  projects?: string[];
  /** Where the terminal it opens runs, when known: a Run's container, or the machine. */
  place?: "container" | "machine";
}

/**
 * One answer: `reason` is the technical cause (for a program), `sentence`
 * what a person reads (the extension's, else the core's generic one).
 */
export type Decision = { decision: "allow" } | { decision: "deny"; reason: string; sentence?: string };

export function askAuthorization(operations: OperationQuestion[]): Promise<Decision[]> {
  if (operations.length === 0) return Promise.resolve([]);
  return request<{ decisions: Decision[] }>("POST", "/authorize", {
    body: { operations },
    label: "POST /authorize",
    silent: true,
  }).then((answer) => answer.decisions);
}

export function isAllowed(decision: Decision | undefined): boolean {
  return decision?.decision !== "deny";
}

/**
 * The sentence a person reads for `decision` when it refuses, `undefined`
 * when it allows (or when there is no answer yet): what a greyed gesture's
 * tooltip says (`disabledReason`).
 */
export function refusalOf(decision: Decision | undefined): string | undefined {
  if (decision?.decision !== "deny") return undefined;
  return decision.sentence?.trim() ? decision.sentence : GENERIC_REFUSAL;
}
