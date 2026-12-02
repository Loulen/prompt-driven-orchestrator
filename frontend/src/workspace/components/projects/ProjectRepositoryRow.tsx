import { CircleDashed, FolderGit2, Layers, Lock, X } from "lucide-react";
import { tildify } from "../../../lib/homePath";
import { IconButton, Select, type SelectOption } from "../../../shared/ui/kit";
import MidPath from "../../../shared/ui/MidPath";
import type { RepoRole } from "../../model/project";
import SourceBranchSelect from "./SourceBranchSelect";

/** The four Rôles de dépôt, as the row's Role menu offers them. */
const ROLE_OPTIONS: SelectOption<RepoRole>[] = [
  { value: "primary", label: "Primary", icon: FolderGit2, hint: "target of New Run" },
  { value: "included_read_write", label: "Included · read-write", icon: Layers },
  { value: "included_read_only", label: "Included · read-only", icon: Lock },
  { value: "not_included", label: "Not included", icon: CircleDashed },
];

const PRIMARY_KEPT = "A project keeps one primary repository: make another one primary first";

/**
 * A repository of the Projet shown in Settings › Projects (CORE-96): its path,
 * its Rôle de dépôt (CONTEXT.md: primary, included read-write or read-only,
 * not included), its source branch (the remote's default, or one fixed by
 * exception), its remote, how many other Projets hold it (ADR-0087, named
 * in the tooltip), and its removal.
 */
export default function ProjectRepositoryRow({
  path,
  home,
  remote,
  alsoIn,
  role,
  branch,
  editRefused,
  onRole,
  onBranch,
  onRemove,
}: {
  path: string;
  home: string | null;
  /** `undefined` while it is read, `null` for a repository without a remote. */
  remote: string | null | undefined;
  alsoIn: string[];
  role: RepoRole;
  /** The branche source it fixes in the Projet, else the remote's default. */
  branch?: string;
  /** CORE-205: why the caller may not change the Projet (its gestures greyed), else absent. */
  editRefused?: string;
  onRole: (role: RepoRole) => void;
  onBranch: (branch: string | null) => void;
  onRemove: () => void;
}) {
  // The primary cannot be demoted: another repository is made primary instead.
  const options = ROLE_OPTIONS.map((option) =>
    role === "primary" && option.value !== "primary" ? { ...option, disabled: true, title: PRIMARY_KEPT } : option,
  );
  return (
    <div className="set-rrow" data-testid="project-repo-row" data-path={path} title={remote ? `${path}\n${remote}` : path}>
      <FolderGit2 size={13} strokeWidth={1.5} aria-hidden />
      <MidPath path={tildify(path, home)} title={false} className="set-rrow__path" testId="project-repo-path" />
      <span
        className="set-rrow__role"
        data-testid="project-repo-role"
        data-role={role}
        title={editRefused ?? (role === "primary" ? "Preselected as the target in New Run" : undefined)}
      >
        <Select<RepoRole>
          size="sm"
          value={role}
          options={options}
          label={`Role of ${path}`}
          disabled={Boolean(editRefused)}
          onChange={(next) => {
            if (next !== role) onRole(next);
          }}
        />
      </span>
      <SourceBranchSelect path={path} branch={branch} editRefused={editRefused} onChange={onBranch} />
      <span
        className="set-mono set-ellipsis set-rrow__remote"
        title={remote ?? "no remote"}
        data-testid="project-repo-remote"
      >
        {remote === undefined ? "…" : (remote ?? "no remote")}
      </span>
      {/* Held even when empty: every row keeps the same columns, so the Role lines up. */}
      <span className="set-rrow__also">
        {alsoIn.length > 0 && (
          <span className="d-chip" title={`Also in ${alsoIn.join(", ")}`} data-testid="project-repo-also-in">
            +{alsoIn.length}
          </span>
        )}
      </span>
      {/* The action's place is held while it hides: showing it on hover never moves the columns. */}
      <span className="set-rrow__act">
        <IconButton
          icon={X}
          label={`Remove ${path} from the project`}
          description="The folder stays on disk"
          disabledReason={editRefused}
          size="sm"
          className="set-hover"
          onClick={onRemove}
          data-testid="project-repo-remove"
        />
      </span>
    </div>
  );
}
