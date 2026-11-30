import type { ReviewRepo } from "../../shared/generated/ReviewRepo";
import type { ReviewRepos } from "../../shared/generated/ReviewRepos";
import { plural } from "../../shared/lib/plural";

// The repositories of a Review (CORE-384): the primary and each writable
// secondary of the Run, one at a time on display. Pure: no React, no fetch.

/** The `Select` value of a repository: its alias, `""` for the primary. */
export function repoValue(id: string | null | undefined): string {
  return id ?? "";
}

/** The repository a `Select` value names: `null` for the primary. */
export function repoOfValue(value: string): string | null {
  return value || null;
}

/** Whether the Review needs a selector: more than one writable repository. */
export function isMultiRepo(repos: ReviewRepos | null | undefined): boolean {
  return (repos?.repos.length ?? 0) > 1;
}

/** `primary · 4 files` / `secondary · rw · 7 files · 2 comments`, the row's meta. */
export function repoHint(r: ReviewRepo): string {
  const parts: string[] = [r.role === "primary" ? "primary" : "secondary · rw"];
  if (r.files !== null) parts.push(plural(r.files, "file"));
  if (r.comments > 0) parts.push(plural(r.comments, "comment"));
  return parts.join(" · ");
}

/** The selector's tooltip: what it lists, and the read-only repositories it leaves out. */
export function repoTitle(repos: ReviewRepos): string {
  const lines = [`Reviewed repository · ${repos.repos.length} writable in this Run`];
  if (repos.read_only.length > 0) lines.push(`Read-only ones (${repos.read_only.join(", ")}) are not reviewed`);
  return lines.join("\n");
}

/** `1/2` — the position of the repository on display among the reviewed ones. */
export function repoPosition(repos: ReviewRepos, repo: string | null): string {
  const i = repos.repos.findIndex((r) => (r.id ?? null) === repo);
  return `${i < 0 ? 1 : i + 1}/${repos.repos.length}`;
}

/** The name a repository goes by: the primary's folder, a secondary's alias. */
export function repoName(repos: ReviewRepos | null | undefined, repo: string | null): string {
  return repos?.repos.find((r) => (r.id ?? null) === repo)?.name ?? repo ?? "primary";
}
