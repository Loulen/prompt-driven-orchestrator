import type { ReviewRepos } from "../../shared/generated/ReviewRepos";
import type { StructuredDiff } from "../../shared/generated/StructuredDiff";
import { request } from "../../shared/http/client";

export function fetchRunDiff(runId: string): Promise<string> {
  return request<string>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/diff`,
    { responseMode: "text", label: `GET /runs/${runId}/diff` },
  );
}

/**
 * Structured Run diff (#748): files → hunks → lines, computed by the daemon in
 * the Run's effective repository. No `from`/`to` = fork point → Run tip, the
 * exact bounds of `run.loc`. An explicit pair compares two Run refs.
 */
export function fetchRunStructuredDiff(
  runId: string,
  refs?: { from?: string; to?: string },
  repo?: string | null,
): Promise<StructuredDiff> {
  const params = new URLSearchParams();
  if (refs?.from) params.set("from", refs.from);
  if (refs?.to) params.set("to", refs.to);
  // CORE-384: a writable secondary's diff, against its own refs.
  if (repo) params.set("repo", repo);
  const qs = params.size > 0 ? `?${params.toString()}` : "";
  return request<StructuredDiff>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/diff/structured${qs}`,
    { label: `GET /runs/${runId}/diff/structured` },
  );
}

/**
 * The repositories the Review of a Run covers (CORE-384): the primary, then
 * each writable secondary, with its changed files and its comments; the
 * read-only ones by name (never reviewed).
 */
export function fetchReviewRepos(runId: string): Promise<ReviewRepos> {
  return request<ReviewRepos>("GET", `/runs/${encodeURIComponent(runId)}/review/repos`, {
    label: `GET /runs/${runId}/review/repos`,
  });
}
