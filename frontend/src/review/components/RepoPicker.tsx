import { FolderGit2 } from "lucide-react";
import { Select } from "../../shared/ui/kit";
import type { SelectOption } from "../../shared/ui/kit";
import type { ReviewRepos } from "../../shared/generated/ReviewRepos";
import { isMultiRepo, repoHint, repoOfValue, repoPosition, repoTitle, repoValue } from "../model/repos";

interface Props {
  repos: ReviewRepos | null;
  /** The repository on display: a secondary's alias, `null` for the primary. */
  value: string | null;
  onChange: (repo: string | null) => void;
  disabled?: boolean;
}

/**
 * The repository selector of the Review page and of the Diff tab (CORE-384): a
 * small `Select` before the refs — repository icon, name, `1/2` — listing
 * each writable repository of the Run with its role, its changed files and
 * its comments. A read-only secondary is never listed (the tooltip names it).
 * Absent for a Run of one writable repository.
 */
export default function RepoPicker({ repos, value, onChange, disabled }: Props) {
  if (!repos || !isMultiRepo(repos)) return null;
  const options: SelectOption[] = repos.repos.map((r) => ({
    value: repoValue(r.id),
    label: r.name,
    icon: FolderGit2,
    hint: repoHint(r),
    title: r.path,
  }));
  return (
    <span className="rv-repo" data-testid="review-repo" data-repo={repoValue(value)}>
      <Select
        size="sm"
        label="Repository"
        icon={FolderGit2}
        value={repoValue(value)}
        onChange={(v) => onChange(repoOfValue(v))}
        options={options}
        search={false}
        meta={repoPosition(repos, value)}
        title={repoTitle(repos)}
        disabled={disabled}
      />
    </span>
  );
}
