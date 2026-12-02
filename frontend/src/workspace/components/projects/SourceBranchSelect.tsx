import { useEffect, useMemo, useState } from "react";
import { GitBranch, Globe } from "lucide-react";
import { Select, type SelectOption } from "../../../shared/ui/kit";
import { listBranches } from "../../api/repos";
import { fixableBranches } from "../../model/projectsSettings";

/** The option that gives the repository back to the default branch of its remote. */
const REMOTE_DEFAULT = "\u0000remote-default";

/**
 * The **Source branch** of a repository in Settings › Projects (ADR draft-la-
 * branche-source-par-defaut-est-distante, design CORE-380): empty, the
 * placeholder « remote default » (`origin/HEAD`), what a Run of the Projet
 * naming no branch is cut from; a branch is fixed by exception (`develop`),
 * cut from its tracking ref. The branches offered are the repository's,
 * read locally once the row shows. A repository without a remote says what
 * its Runs are really cut from: its local HEAD (`main · local`).
 */
export default function SourceBranchSelect({
  path,
  branch,
  editRefused,
  onChange,
}: {
  path: string;
  /** The branch the repository fixes, else `undefined` (the remote's default). */
  branch: string | undefined;
  editRefused?: string;
  onChange: (branch: string | null) => void;
}) {
  const [names, setNames] = useState<string[]>([]);
  /** The local HEAD's branch of a repository without a remote, else `null`. */
  const [localHead, setLocalHead] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    listBranches(path)
      .then((list) => {
        if (!live) return;
        setNames(fixableBranches(list.branches));
        const source = list.default_source;
        setLocalHead(source?.kind === "local_head" ? source.name : null);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [path]);

  const options = useMemo<SelectOption<string>[]>(() => {
    const offered = branch && !names.includes(branch) ? [branch, ...names] : names;
    const unfixed: SelectOption<string> = localHead
      ? { value: REMOTE_DEFAULT, label: defaultLabel(localHead), icon: GitBranch, hint: "no remote: local HEAD" }
      : { value: REMOTE_DEFAULT, label: "remote default", icon: Globe, hint: "origin/HEAD" };
    return [
      unfixed,
      ...offered.map((name) => ({ value: name, label: name, icon: GitBranch, group: "Fixed branch" })),
    ];
  }, [branch, names, localHead]);
  const placeholder = localHead ? defaultLabel(localHead) : "remote default";
  const unfixedTitle = localHead
    ? `No remote: Runs of the Project start from the local HEAD (${localHead})`
    : "Runs of the Project start from the default branch of the remote (origin/HEAD), fetched";

  return (
    <span
      className="set-rrow__branch"
      data-testid="project-repo-branch"
      data-branch={branch ?? ""}
      title={editRefused ?? (branch ? `Runs of the Project start from ${branch} (its tracking ref)` : unfixedTitle)}
    >
      <Select<string>
        size="sm"
        mono
        value={branch ?? null}
        placeholder={placeholder}
        options={options}
        label={`Source branch of ${path}`}
        disabled={Boolean(editRefused)}
        onChange={(next) => {
          const fixed = next === REMOTE_DEFAULT ? null : next;
          if (fixed !== (branch ?? null)) onChange(fixed);
        }}
      />
    </span>
  );
}

/** The unfixed choice of a repository without a remote: its local HEAD. */
function defaultLabel(localHead: string): string {
  return `${localHead} · local`;
}
