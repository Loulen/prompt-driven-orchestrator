/**
 * The Runs as the run context serves them: the list, a Run's detail and its
 * event log, its drift from its source, and forgetting it.
 */

import type { RunBranches } from "../../shared/generated/RunBranches";
import type { RunState } from "../../shared/generated/RunState";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { DaemonEvent } from "../../shared/generated/DaemonEvent";
import type { SourceDrift } from "../../shared/generated/SourceDrift";
import { request } from "../../shared/http/client";

/** A Run's detail: its projection, filled with what the daemon reads live. */
export function fetchRun(runId: string): Promise<RunState> {
  return request<RunState>("GET", `/runs/${encodeURIComponent(runId)}`);
}

/** The branches a Run took, edge by edge and lap by lap. */
export function fetchRunBranches(runId: string): Promise<RunBranches> {
  return request<RunBranches>("GET", `/runs/${encodeURIComponent(runId)}/branches`);
}

/** Every event of a Run's log, in append order (`[]` for an unknown Run). */
export function fetchRunEvents(runId: string): Promise<DaemonEvent[]> {
  return request<DaemonEvent[]>("GET", `/runs/${encodeURIComponent(runId)}/events`);
}

/** The Runs of the list: every Run but the archived ones (CORE-377). */
export function fetchRuns(): Promise<RunListEntry[]> {
  return request<RunListEntry[]>("GET", "/runs");
}

/** A page of archived Runs, and how many the query keeps in all. */
export interface ArchivedPage {
  runs: RunListEntry[];
  total: number;
  /** How many of them are an Archivage incomplet (CORE-586), loaded or not. */
  incomplete?: number;
}

/**
 * A page of the section Archived (`runListQuery.ts` writes `query`): the
 * archived Runs the daemon filters, the most recently archived first, and
 * their number (`X-Total-Count`), and how many of them are an incomplete
 * archive (`X-Archive-Incomplete-Count`).
 */
export async function fetchArchivedRuns(query: string, signal?: AbortSignal): Promise<ArchivedPage> {
  const resp = await request<Response>("GET", `/runs?${query}`, { responseMode: "raw", signal });
  if (!resp.ok) throw new Error(`Loading archived runs: ${resp.status}`);
  const runs = (await resp.json()) as RunListEntry[];
  const total = Number(resp.headers.get("x-total-count") ?? runs.length);
  const incomplete = Number(resp.headers.get("x-archive-incomplete-count") ?? 0);
  return {
    runs,
    total: Number.isFinite(total) ? total : runs.length,
    incomplete: Number.isFinite(incomplete) ? incomplete : 0,
  };
}

export function forgetRun(runId: string): Promise<void> {
  return request<void>(
    "DELETE",
    `/runs/${encodeURIComponent(runId)}`,
    { responseMode: "void", label: "Forgetting run" },
  );
}

/**
 * A Run's drift from its source branch since the fork (#803, ADR-0070 §4).
 *
 * A pure READ over local refs — it never fetches, because opening a Run must not
 * put traffic on someone's repository. `unavailable` is a 200, not an error: an
 * archived Run whose branch was cleaned up is the expected end of a Run's life.
 */
export function fetchSourceDrift(runId: string): Promise<SourceDrift> {
  return request<SourceDrift>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/source-drift`,
    { label: `GET /runs/${runId}/source-drift` },
  );
}
