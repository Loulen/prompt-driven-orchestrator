/**
 * The remotes a fetch could not read, in a repository that has several: each
 * is read on its own, so one that fails says nothing of the others. The daemon
 * refuses a Run cut from a branch of one of them, and starts any other.
 */

import type { BranchFetchError } from "../../shared/generated/BranchFetchError";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { UnreadRemote } from "../../shared/generated/UnreadRemote";

/** The unread remote the tracking ref `ref` (`second/feature`) comes from. */
export function unreadRemoteOf(
  ref: string | null | undefined,
  unread: UnreadRemote[],
): UnreadRemote | undefined {
  return unread
    .filter((r) => ref?.startsWith(`${r.remote}/`))
    .sort((a, b) => b.remote.length - a.remote.length)[0];
}

/**
 * The unread remote a cut from `value` needs, which refuses the Run. A local
 * branch needs none: it is cut as it is on disk.
 */
export function neededUnreadRemote(
  value: string,
  branch: BranchRef | undefined,
  unread: UnreadRemote[],
): UnreadRemote | undefined {
  return branch?.kind === "local" ? undefined : unreadRemoteOf(value, unread);
}

/**
 * Why the numbers of `value` are not known: the failure of the remote it (or
 * the upstream of a local branch) comes from when several were read, else the
 * repository's own.
 */
export function fetchErrorOf(
  value: string,
  branch: BranchRef | undefined,
  fetchError: BranchFetchError | null,
  unread: UnreadRemote[],
): BranchFetchError | null {
  if (unread.length === 0) return fetchError;
  const remote = unreadRemoteOf(branch?.kind === "local" ? branch.upstream : value, unread);
  return remote ? { kind: "failed", message: remote.message } : null;
}
