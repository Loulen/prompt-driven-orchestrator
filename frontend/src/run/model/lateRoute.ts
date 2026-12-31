import { ApiError } from "../../shared/http/client";

/**
 * The nodes that already ran, by id, when `error` is the refusal of a route that
 * comes too late (`409 next_node_already_ran`); `null` for any other error, or
 * when the refusal names none.
 */
export function alreadyRanOf(error: unknown): string[] | null {
  if (!(error instanceof ApiError) || error.status !== 409) return null;
  const body = error.body as { error?: unknown; already_ran?: unknown } | null | undefined;
  if (body?.error !== "next_node_already_ran" || !Array.isArray(body.already_ran)) return null;
  const ran = body.already_ran.filter((id): id is string => typeof id === "string");
  return ran.length > 0 ? ran : null;
}
