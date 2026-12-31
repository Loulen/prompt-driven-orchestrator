import { useState } from "react";
import type { CloneJob } from "../../../shared/generated/CloneJob";
import { cancelClone } from "../../api/repos";
import { useClones } from "../../store/useClones";
import { FolderGit2, Pencil, Plus, SlidersHorizontal, Trash2 } from "lucide-react";
import { Button, EmptyState, IconButton, TextInput } from "../../../shared/ui/kit";
import { memberBranchOf, repoRoleOf, type Project, type RepoRole } from "../../model/project";
import { alsoIn, recentToAdd, runCount, type ProjectRepository } from "../../model/projectsSettings";
import FsExplorerModal from "../FsExplorerModal";
import AddRepositoryMenu, { type AddRepositoryChoice } from "./AddRepositoryMenu";
import CloneRepositoryForm from "./CloneRepositoryForm";
import NewRepositoryForm from "./NewRepositoryForm";
import ProjectRepositoryRow from "./ProjectRepositoryRow";

/** What the detail of a Projet asks its page to do; each rejects with the sentence to show. */
export interface ProjectGestures {
  rename: (name: string) => Promise<void>;
  addRepository: (path: string) => Promise<void>;
  /** Validates the folder picked in the explorer, then adds it. */
  addLocalFolder: (path: string) => Promise<void>;
  /** Creates a repository for this Projet (`parent` `null`: in the clones folder) and adds it. */
  createRepository: (parent: string | null, name: string) => Promise<void>;
  /** Clones `url` (into `path` when given) for this Projet, in the daemon (CORE-97). */
  cloneRepository: (url: string, path: string | null) => Promise<CloneJob>;
  /** A clone of this Projet ended: read the Projets again. */
  refresh: () => void;
  removeRepository: (path: string) => Promise<void>;
  /** Sets the Rôle de dépôt of a repository of the Projet. */
  setRole: (path: string, role: RepoRole) => Promise<void>;
  /** Fixes the branche source of a repository of the Projet (`null`: the remote's default). */
  setBranch: (path: string, branch: string | null) => Promise<void>;
  /** Opens the confirmation; the page deletes. */
  askDelete: () => void;
  /** Opens the Projet's other settings (agent, skills, provisioning, extensions). */
  openSettings: () => void;
}

/**
 * The detail of a Projet in Settings › Projects (CORE-96): its name (the
 * pencil renames it), how many Runs were launched in it, its repositories and
 * the Rôle de dépôt of each (primary, included, not included) and its source
 * branch, « Add
 * repository » and « Delete project ». Read-only
 * when the caller may not update the Projet.
 */
export default function ProjectDetail({
  project,
  projects,
  runs,
  remotes,
  fromProjects,
  recent,
  home,
  editRefused,
  deleteRefused,
  browseRefused,
  createRepositoryRefused,
  gestures,
}: {
  project: Project;
  projects: Project[];
  runs: number;
  remotes: Map<string, string | null>;
  /** The repositories of the caller's other Projets it may bring in (« From my Projects »). */
  fromProjects: ProjectRepository[];
  recent: string[];
  home: string | null;
  /** CORE-205: why the caller may not change it (its gestures greyed), else absent. */
  editRefused?: string;
  /** CORE-205: why the caller may not delete it (Delete greyed), else absent. */
  deleteRefused?: string;
  /** CORE-205: why the caller may not read the disk, else absent. */
  browseRefused?: string;
  /** CORE-205: why the caller may not create a repository for this Projet, else absent. */
  createRepositoryRefused?: string;
  gestures: ProjectGestures;
}) {
  const editable = !editRefused;
  const [renaming, setRenaming] = useState<string | null>(null);
  const [adding, setAdding] = useState<"local" | "new" | "clone" | null>(null);
  const [cloneUrl, setCloneUrl] = useState("");
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(() => new Set());
  // The URL each clone started here was typed with: a clone shows it without
  // its credentials, « Try again » takes it back whole.
  const [typedUrls, setTypedUrls] = useState<ReadonlyMap<string, string>>(() => new Map());
  // The clones of this Projet, read again while one runs: one started before
  // Settings was last closed shows where it is.
  const { jobs, track } = useClones(editable, (job) => {
    if (job.state === "done" && job.project_ids.includes(project.id)) gestures.refresh();
  });
  const clones = jobs.filter(
    (job) =>
      job.project_ids.includes(project.id) &&
      (job.state === "running" || (job.state === "failed" && !dismissed.has(job.id))),
  );
  // A failed clone, once read, is dismissed for good: the daemon drops it from
  // its list, so it does not come back when Settings opens again.
  function dismiss(id: string) {
    setDismissed((prev) => new Set(prev).add(id));
    void cancelClone(id).catch(() => {});
  }
  // Why the last gesture was refused: it goes with the next one, a form opened
  // to add a repository another way included (CORE-729).
  const [error, setError] = useState<string | null>(null);

  async function attempt(gesture: () => Promise<void>): Promise<boolean> {
    setError(null);
    try {
      await gesture();
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    }
  }

  async function commitRename() {
    if (renaming === null) return;
    const name = renaming.trim();
    if (!name || name === project.name) {
      setRenaming(null);
      return;
    }
    if (await attempt(() => gestures.rename(name))) setRenaming(null);
  }

  function choose(choice: AddRepositoryChoice) {
    setError(null);
    if (choice.kind === "recent" || choice.kind === "project") void attempt(() => gestures.addRepository(choice.path));
    else {
      if (choice.kind === "clone") setCloneUrl("");
      setAdding(choice.kind);
    }
  }

  return (
    <div className="set-pdet" data-testid="project-detail" data-project-id={project.id}>
      <div className="set-pdet__head">
        {renaming !== null ? (
          <TextInput
            autoFocus
            value={renaming}
            aria-label="Project name"
            data-testid="project-rename-input"
            className="set-pdet__rename"
            onChange={(e) => setRenaming(e.target.value)}
            onBlur={() => void commitRename()}
            onKeyDown={(e) => {
              if (e.key === "Enter") void commitRename();
              if (e.key === "Escape") {
                e.preventDefault();
                setRenaming(null);
              }
            }}
          />
        ) : (
          <span className="set-pdet__name" title={project.name} data-testid="project-detail-name">
            {project.name}
          </span>
        )}
        {renaming === null && (
          <IconButton
            icon={Pencil}
            label="Rename project"
            size="sm"
            disabledReason={editRefused}
            onClick={() => setRenaming(project.name)}
            data-testid="project-rename"
          />
        )}
        <span className="set-pdet__runs" data-testid="project-detail-runs">
          {runCount(runs)}
        </span>
        {!editable && (
          <span className="d-chip" title={editRefused} data-testid="project-read-only">
            read-only
          </span>
        )}
        <span className="d-grow" />
        <Button
          size="sm"
          icon={SlidersHorizontal}
          onClick={gestures.openSettings}
          title={editRefused ? undefined : "Agent, skills, worktree provisioning and extension settings of this project"}
          disabledReason={editRefused}
          data-testid="project-more-settings"
        >
          Edit
        </Button>
        <IconButton
          icon={Trash2}
          label={`Delete ${project.name}`}
          tone="danger"
          disabledReason={deleteRefused}
          onClick={gestures.askDelete}
          data-testid="project-delete"
        />
      </div>

      <div className="set-pdet__repos" data-testid="project-detail-repos">
        {project.members.length === 0 ? (
          <EmptyState icon={FolderGit2} layout="row">
            No repository
          </EmptyState>
        ) : (
          <div className="set-rrow set-rrow--head" aria-hidden data-testid="project-repo-head">
            <span className="set-rrow__path">Repository</span>
            <span className="set-rrow__role">Role</span>
            <span className="set-rrow__branch">Source branch</span>
            <span className="set-rrow__remote">Remote</span>
            <span className="set-rrow__also" />
            <span className="set-rrow__act" />
          </div>
        )}
        {project.members.map((path) => (
          <ProjectRepositoryRow
            key={path}
            path={path}
            home={home}
            remote={remotes.get(path)}
            alsoIn={alsoIn(projects, project.id, path)}
            role={repoRoleOf(project, path) ?? "not_included"}
            editRefused={editRefused}
            branch={memberBranchOf(project, path)}
            onRole={(role) => void attempt(() => gestures.setRole(path, role))}
            onBranch={(branch) => void attempt(() => gestures.setBranch(path, branch))}
            onRemove={() => void attempt(() => gestures.removeRepository(path))}
          />
        ))}
      </div>

      {error && (
        <div className="set-row__note set-row__note--failed" role="alert" data-testid="project-detail-error">
          <span className="set-wrap">{error}</span>
        </div>
      )}

      {clones.map((job) => (
        <CloneRepositoryForm
          key={job.id}
          home={home}
          projectName={project.name}
          job={job}
          onCancel={() => dismiss(job.id)}
          onCancelClone={() => void cancelClone(job.id).then(track).catch(() => {})}
          onRetry={() => {
            setError(null);
            dismiss(job.id);
            setCloneUrl(typedUrls.get(job.id) ?? job.url);
            setAdding("clone");
          }}
        />
      ))}

      {editRefused ? (
        <span className="self-start">
          <Button size="sm" icon={Plus} disabledReason={editRefused} data-testid="project-add-repo">
            Add repository
          </Button>
        </span>
      ) : adding === "clone" ? (
          <CloneRepositoryForm
            // A retry fills the form again.
            key={cloneUrl}
            home={home}
            projectId={project.id}
            projectName={project.name}
            pathRefused={browseRefused}
            initialUrl={cloneUrl}
            onClone={async (url, path) => {
              setError(null);
              const job = await gestures.cloneRepository(url, path);
              setTypedUrls((prev) => new Map(prev).set(job.id, url));
              track(job);
              if (job.state === "done") gestures.refresh();
              setAdding(null);
            }}
            onCancel={() => setAdding(null)}
          />
        ) : adding === "new" ? (
          <NewRepositoryForm
            home={home}
            browseRefused={browseRefused}
            onCreate={async (parent, name) => {
              setError(null);
              await gestures.createRepository(parent, name);
              setAdding(null);
            }}
            onCancel={() => setAdding(null)}
          />
        ) : (
          <AddRepositoryMenu
            fromProjects={fromProjects}
            recent={recentToAdd(
              recent,
              project,
              fromProjects.map((repo) => repo.path),
            )}
            home={home}
            browseRefused={browseRefused}
            createRepositoryRefused={createRepositoryRefused}
            onChoose={choose}
          />
        )}

      {adding === "local" && (
        <FsExplorerModal
          title="Add a local repository"
          confirmLabel="Add this repository"
          // Opens beside the Projet's first repository, where its others likely are.
          startPath={project.members[0]?.replace(/\/[^/]+\/?$/, "") || undefined}
          onPick={(path) => void attempt(() => gestures.addLocalFolder(path))}
          onClose={() => setAdding(null)}
        />
      )}
    </div>
  );
}
