/**
 * The **branche source par défaut** as the launch form shows it (ADR
 * draft-la-branche-source-par-defaut-est-distante): the row that leads the
 * quick pick, and what the field says of it on hover.
 */

import type { BranchFetchError } from "../../shared/generated/BranchFetchError";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";
import { relativeLong } from "../../shared/ui/kit/relativeDateFormat";

/**
 * The row of the default branche source: the listed branch when the list
 * carries it, else a remote-tracking row (`origin/main` is dropped beside a
 * local `main`, #571) with the tip's age and subject the default carries.
 * `null` for a detached HEAD, which names no branch.
 */
export function defaultSourceRow(
  branches: BranchRef[],
  source: DefaultSource | null | undefined,
): BranchRef | null {
  if (!source || source.name === "HEAD") return null;
  const listed = branches.find((b) => b.name === source.name);
  if (listed) return listed;
  return {
    name: source.name,
    kind: source.kind === "local_head" ? "local" : "remote",
    upstream: null,
    ahead: null,
    behind: null,
    last_commit_at: source.last_commit_at,
    last_commit_subject: source.last_commit_subject,
    head: false,
  };
}

/**
 * Whether `value` is the repository's default branche source: the field then
 * says `default` (or `local`, without a remote) instead of the tip's age.
 */
export function isDefaultSource(
  value: string,
  defaultSource: DefaultSource | null | undefined,
): defaultSource is DefaultSource {
  return !!defaultSource && value !== "" && value === defaultSource.name;
}

/**
 * What the default branche source means, for the field's tooltip (design
 * CORE-380: the detail is on hover only, never a help line).
 */
export function defaultSourceTitle(
  source: DefaultSource,
  freshness: { fetching: boolean; fetchError: BranchFetchError | null; lastFetchAt: string | null },
  now: number = Date.now(),
): string {
  if (source.kind === "local_head") {
    return `${source.name} · no remote: the Run starts from the local HEAD of ${source.name}`;
  }
  const what =
    source.kind === "fixed"
      ? `${source.name} · source branch fixed for this repository in the Project`
      : `${source.name} · default branch of the remote (origin/HEAD)`;
  if (freshness.fetching) return `${what}\nFetching…`;
  if (freshness.fetchError) return `${what}\nFetch failed: as of the last fetch`;
  const age = relativeLong(freshness.lastFetchAt, now);
  const fetched = age == null ? "Never fetched" : `Fetched ${age}`;
  const ahead = source.ahead_of_local;
  const gap =
    source.local && ahead != null
      ? ` · ${ahead === 0 ? "level with" : `${ahead} commit${ahead === 1 ? "" : "s"} ahead of`} your local ${source.local}`
      : "";
  return `${what}\n${fetched}${gap}`;
}
