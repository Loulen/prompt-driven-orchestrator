import { useMemo } from "react";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";
import { filterBranches, groupBranches } from "../model/branchSelect";
import { defaultSourceRow, isDefaultSource } from "../model/defaultSource";

/**
 * The rows of the source-branch quick pick (#802): the held value as a
 * branch, the default branche source in a group of its own (ADR draft-la-
 * branche-source-par-defaut-est-distante), then the local and remote groups,
 * filtered by `query`, and the flat list the keyboard walks.
 */
export function useBranchRows(
  branches: BranchRef[],
  value: string,
  defaultSource: DefaultSource | null,
  query: string,
) {
  /**
   * The held value as a branch. When the list does not carry it, that is normally
   * the upstream the sync popover just switched to: #571 drops `origin/main` while
   * a local `main` tracks it, so the commonest target of the shortcut is precisely the
   * ref that is never listed. Its kind comes from EVIDENCE — some listed branch
   * names it as its upstream — never from the shape of the name, because a *local*
   * branch may legitimately be called `origin/x` (#571).
   */
  const selected = useMemo(() => {
    const listed = branches.find((b) => b.name === value);
    if (listed) return listed;
    if (value && branches.some((b) => b.upstream === value)) {
      return { name: value, kind: "remote" } as BranchRef;
    }
    // The remote default (`origin/main`) the list drops beside a local `main`.
    if (isDefaultSource(value, defaultSource) && defaultSource.kind !== "local_head") {
      return { name: value, kind: "remote" } as BranchRef;
    }
    return undefined;
  }, [branches, value, defaultSource]);

  // The default branche source leads the list, in a group of its own; the
  // groups below no longer repeat it.
  const defaultRow = useMemo(
    () => defaultSourceRow(branches, defaultSource),
    [branches, defaultSource],
  );
  const { locals, remotes } = useMemo(() => {
    const rest = defaultRow ? branches.filter((b) => b.name !== defaultRow.name) : branches;
    return groupBranches(rest);
  }, [branches, defaultRow]);
  const visibleDefault = useMemo(
    () => (defaultRow ? filterBranches([defaultRow], query) : []),
    [defaultRow, query],
  );
  const visibleLocals = useMemo(() => filterBranches(locals, query), [locals, query]);
  const visibleRemotes = useMemo(() => filterBranches(remotes, query), [remotes, query]);
  // One flat list behind the rendered groups: ↑↓ walk the rows as they read,
  // crossing the Default → Local → Remote boundaries without a special case.
  const navigable = useMemo(
    () => [...visibleDefault, ...visibleLocals, ...visibleRemotes],
    [visibleDefault, visibleLocals, visibleRemotes],
  );
  return { selected, locals, remotes, visibleDefault, visibleLocals, visibleRemotes, navigable };
}
