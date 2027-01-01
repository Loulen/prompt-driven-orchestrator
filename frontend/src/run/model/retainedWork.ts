/**
 * The **Travail retenu** of a Run as the UI reads it (CONTEXT.md, ADR-0142): the body of a refused
 * archive (`409 work_not_retained`) or of its dry run names, by Run then by
 * repository, what archiving would lose. Pure: the dialogs render it.
 */

/** Why a repository's work is not retained. Unknown reasons are kept as is. */
export type LossReason =
  | "not_integrated"
  | "uncommitted"
  | "unreadable"
  | "runner_clone"
  | "runner_unreachable"
  | "set_aside"
  | (string & {});

export interface LostCommit {
  sha: string;
  subject: string;
}

/** What archiving would lose in one repository. */
export interface RepoLoss {
  repo: string;
  reason: LossReason;
  commits: LostCommit[];
  files: string[];
  /** Why git (or the Runner) could not tell; for `not_integrated`, why the remote could not be read. */
  detail?: string;
  /** The branch holding the work, when the daemon names it. */
  branch?: string;
  /** The provided Runner whose clone it is, when the daemon names it. */
  runner?: string;
}

/** What archiving would lose of one Run, by repository. */
export interface RunLoss {
  run_id: string;
  repos: RepoLoss[];
}

/** The wire `error` of an archive refused for want of a retained work. */
export const WORK_NOT_RETAINED = "work_not_retained";

function asRepoLoss(raw: unknown): RepoLoss | null {
  const r = raw as Partial<RepoLoss> | null;
  if (!r || typeof r.repo !== "string" || typeof r.reason !== "string") return null;
  return {
    repo: r.repo,
    reason: r.reason,
    commits: Array.isArray(r.commits)
      ? r.commits.filter((c): c is LostCommit => typeof c?.sha === "string").map((c) => ({ sha: c.sha, subject: String(c.subject ?? "") }))
      : [],
    files: Array.isArray(r.files) ? r.files.filter((f): f is string => typeof f === "string") : [],
    ...(typeof r.detail === "string" ? { detail: r.detail } : {}),
    ...(typeof r.branch === "string" ? { branch: r.branch } : {}),
    ...(typeof r.runner === "string" ? { runner: r.runner } : {}),
  };
}

/** The Runs a verdict body (`runs`) lists, the malformed entries dropped. */
export function lossesOf(body: unknown): RunLoss[] {
  const runs = (body as { runs?: unknown } | null)?.runs;
  if (!Array.isArray(runs)) return [];
  return runs.flatMap((raw) => {
    const run = raw as { run_id?: unknown; repos?: unknown } | null;
    if (typeof run?.run_id !== "string" || !Array.isArray(run.repos)) return [];
    const repos = run.repos.map(asRepoLoss).filter((r): r is RepoLoss => r !== null);
    return repos.length > 0 ? [{ run_id: run.run_id, repos }] : [];
  });
}

/**
 * What a refused archive says would be lost, read from the error the client
 * threw (an `ApiError` carrying a `409 work_not_retained` body); `null` for
 * any other failure.
 */
export function workNotRetainedOf(error: unknown): RunLoss[] | null {
  const e = error as { status?: unknown; body?: unknown } | null;
  if (e?.status !== 409) return null;
  if ((e.body as { error?: unknown } | null)?.error !== WORK_NOT_RETAINED) return null;
  const losses = lossesOf(e.body);
  return losses.length > 0 ? losses : null;
}

/** What a set of losses adds up to: distinct commits, files, clones and repositories git could not check. */
export interface LossCounts {
  commits: number;
  files: number;
  uncheckedClones: number;
  unreadable: number;
}

export function lossCounts(losses: RunLoss[]): LossCounts {
  const shas = new Set<string>();
  const counts: LossCounts = { commits: 0, files: 0, uncheckedClones: 0, unreadable: 0 };
  for (const run of losses) {
    for (const repo of run.repos) {
      for (const c of repo.commits) shas.add(c.sha);
      counts.files += repo.files.length;
      if (repo.reason === "runner_unreachable") counts.uncheckedClones += 1;
      else if (repo.reason === "unreadable") counts.unreadable += 1;
    }
  }
  counts.commits = shas.size;
  return counts;
}

function counted(n: number, one: string, many: string, single?: string): string {
  if (n === 1) return single ?? `1 ${one}`;
  return `${n} ${many}`;
}

/** « 2 commits, 1 file, an unchecked clone »; empty when nothing is counted. */
export function lossSummary(counts: LossCounts): string {
  const parts: string[] = [];
  if (counts.commits > 0) parts.push(counted(counts.commits, "commit", "commits"));
  if (counts.files > 0) parts.push(counted(counts.files, "file", "files"));
  if (counts.uncheckedClones > 0)
    parts.push(counted(counts.uncheckedClones, "", "unchecked clones", "an unchecked clone"));
  if (counts.unreadable > 0)
    parts.push(counted(counts.unreadable, "", "unreadable repositories", "an unreadable repository"));
  return parts.join(", ");
}

/** The dialog's consequence: « Loses 2 commits, 1 file ». */
export function lossConsequence(losses: RunLoss[]): string {
  const summary = lossSummary(lossCounts(losses));
  return summary ? `Loses ${summary}` : "Loses its work";
}

/** The last path segment of a repository: `/home/me/pdo` reads `pdo`. */
export function repoName(repo: string): string {
  const parts = repo.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || repo;
}

/**
 * The branch holding a Run's work in a repository: the daemon's when it names
 * one, else the Run's own `pdo/run-<id>`, the branch the archive deletes (the
 * refusal body of CORE-582 does not name it).
 */
export function branchOf(runId: string, repo: RepoLoss): string {
  return repo.branch ?? `pdo/run-${runId}`;
}

/** The provided Runner's name of an unreachable clone. */
export function runnerOf(repo: RepoLoss): string {
  return repo.runner ?? repo.detail ?? repoName(repo.repo);
}

/** Why a repository's work is not retained, in a line for a person. */
export function reasonText(repo: RepoLoss): string {
  switch (repo.reason) {
    case "not_integrated":
      return `not merged, no other branch holds its head${repo.detail ? `. ${repo.detail}` : ""}`;
    case "uncommitted":
      return "files not committed";
    case "unreadable":
      return repo.detail ? `git could not tell: ${repo.detail}` : "git could not tell";
    case "runner_clone":
      return "its Runner's clone holds work not pushed";
    case "runner_unreachable":
      return `Runner ${runnerOf(repo)} did not answer: its clone could not be checked.`;
    case "set_aside":
      return "set aside: only its resume point holds this work";
    default:
      return repo.detail ?? repo.reason.replace(/_/g, " ");
  }
}
