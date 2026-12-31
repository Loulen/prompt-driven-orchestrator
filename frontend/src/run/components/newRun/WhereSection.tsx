import { useMemo, useRef, useState } from "react";
import { useRefusal } from "../../../shared/authorization/useRefusals";
import { Briefcase, FolderPlus, Globe, Info, Link2, Plus, SquareDashed } from "lucide-react";
import LockedRepo from "../../../trigger/components/lockedGuard/LockedRepo";
import RepoCombobox from "../../../workspace/components/RepoCombobox";
import SecondaryRepoRow from "../SecondaryRepoRow";
import SourceBranchField from "../../../workspace/components/SourceBranchField";
import ProjectEditModal from "../../../workspace/components/ProjectEditModal";
import { useProjectRights } from "../../../workspace/store/useProjectRights";
import type { NewRunForm } from "../../store/newRun/useNewRunForm";
import { memberBranchOf, type Project } from "../../../workspace/model/project";
import { useRunCreationRightsStore } from "../../store/runCreationRightsStore";
import { hiddenProjectsNote, isRestricted, repoGroups } from "../../model/runCreationRights";
import { projectDefaultSecondaries, projectRepoGroups } from "../../model/launchProject";
import { isRemoteUrl } from "../../../workspace/model/clone";
import { Button } from "../../../shared/ui/kit";
import FormRow from "../../../shared/ui/FormRow";
import MidPath from "../../../shared/ui/MidPath";
import { useFocusWhenGone } from "../../../shared/ui/useFocusWhenGone";
import { tildify } from "../../../lib/homePath";
import ProjectCombobox from "./ProjectCombobox";
import RemoteRepoHint from "./RemoteRepoHint";

/** The « primary » pill beside the Projet's primary repository: never over the path. */
function DefaultPill({ of, testId }: { of: string; testId?: string }) {
  return (
    <span className="d-chip ln-pill" title={`Primary repository of ${of} (Settings › Projects)`} data-testid={testId}>
      primary
    </span>
  );
}

/**
 * CORE-383: what « No repository » means, in the dashed box under the field — and, with no
 * Projet chosen, why the Run may not launch yet.
 */
function NoRepoNote({ projectName, reason }: { projectName: string | null; reason?: string }) {
  return (
    <div className="ln-norepo" data-testid="no-repo-note">
      <SquareDashed size={12} strokeWidth={1.5} className="ln-faint" aria-hidden />
      <p>
        <strong>No repository.</strong> The nodes work in <code>work/</code> under the Run&apos;s folder (under the
        Runs root, else <code>~/.pdo/runs/&lt;id&gt;/</code>).
      </p>
      <p>
        No branch, commit, merge-back, Diff nor Review: only the artifacts remain.
        {projectName && <> The Run stays in {projectName}.</>}
      </p>
      {reason && (
        <span className="ln-err" data-testid="no-repo-project-required">
          {reason}
        </span>
      )}
    </div>
  );
}

/**
 * ── WHERE ── the Projet the Run is launched in (ADR-0087), its target
 * repository (the Projet's default primary, preselected; or a URL, cloned
 * first, CORE-97), the source branch, then the Projet's other repositories as
 * checkable secondaries — those it includes by default checked, in their mode
 * (CONTEXT.md § *Rôle de dépôt*), the others read-only once checked — and the
 * secondaries outside the Projet (#465). With no Projet yet, one can be created from here.
 */
export default function WhereSection({ form, repoExplorerStartPath }: { form: NewRunForm; repoExplorerStartPath?: string }) {
  const {
    branches, defaultSource, branchesLoading, sourceBranch, setSourceBranch, lastFetchAt, branchFetchError, unreadRemotes,
    branchesFetching, refetchRemotes, rereadBranches, fastForward, targetRepo, repoValid,
    repoError, repoValidating, chooseRepo, mode, secondaryRepos,
    recentRepos, updateSecondary, removeSecondary, addSecondary, settings,
    offeredProjects, allowNoProject, launchProject, projectNote, chooseProject, projectRepos,
    toggleProjectSecondary, outsideProjectReason, projectId, remoteUrl, projects, loadPipelines,
    searchOnly, pickRepo, projectFromRepo, ambiguousReason, prefillMarked, prefillOrigin,
    noRepo, setNoRepo, noRepoReason, repoRefusal,
  } = form;
  // CORE-383: « No repository » is offered to a Run only; chosen, the rows of a repository go.
  const noRepoOffered = mode === "run";
  const withoutRepo = noRepoOffered && noRepo;
  const repoRows = repoValid && !withoutRepo;
  // CORE-5: where the caller may create a Run. Restricted, the field offers the
  // repositories of the allowed Projets only, and the loupe is greyed, with
  // why, when the disk may not be browsed (CORE-205).
  const rights = useRunCreationRightsStore((s) => s.rights);
  const rightsProjects = useRunCreationRightsStore((s) => s.projects);
  const refreshRights = useRunCreationRightsStore((s) => s.refresh);
  const restricted = isRestricted(rights);
  const home = settings?.home ?? null;
  const isProjectDefault =
    launchProject != null && targetRepo.trim() !== "" && launchProject.primary_repo === targetRepo.trim();
  // In a Projet, the field offers its repositories, then the recents; in none,
  // the recents (or, restricted, the repositories of the allowed Projets).
  // Search-only, the repositories of the chosen Projet, else of every Projet
  // offered, nothing else.
  const groups = searchOnly
    ? projectRepoGroups(offeredProjects, launchProject)
    : launchProject
    ? [
        { label: launchProject.name, repos: launchProject.members },
        ...(restricted ? [] : [{ label: "Recent", repos: recentRepos.filter((r) => !launchProject.members.includes(r)) }]),
      ]
    : restricted
      ? repoGroups(rights, recentRepos, rightsProjects)
      : undefined;
  // A secondary that is one of the Projet's repositories shows among them,
  // whichever way it was added; the others are « outside » the Projet.
  const projectPaths = new Set(projectRepos);
  const outside = secondaryRepos
    .map((repo, index) => ({ repo, index }))
    .filter(({ repo }) => !projectPaths.has(repo.path.trim()));
  const showProject = offeredProjects.length > 0 || projectId !== null;
  // Repositories checked from the Projet's defaults: the form says where from.
  const hasDefaults = projectDefaultSecondaries(launchProject).some((repo) =>
    secondaryRepos.some((r) => r.fromProject && r.path.trim() === repo.path),
  );
  // No Projet at all yet: one may be created here, over the form.
  const noProjectYet = !showProject && projects !== null && projects.length === 0;
  const projectRightsAnswer = useProjectRights(projects ?? [], noProjectYet);
  const [creating, setCreating] = useState(false);
  const repoField = useRef<HTMLInputElement>(null);
  // The clone done, the line under the field goes, its focused control with it.
  const holdRepoFocus = useFocusWhenGone(repoField);
  // The other Projets holding a repository (ADR-0087): than the one chosen,
  // or than the group it is listed under.
  const alsoIn = (path: string, besides = launchProject?.id) =>
    offeredProjects.filter((p) => p.id !== besides && p.members.includes(path)).map((p) => p.name);
  const alsoMark = (others: string[]) =>
    others.length > 0 ? (
      <span className="ln-faint ln-also" title={`Also in ${others.join(", ")}`} data-testid="repo-also-in">
        +{others.length}
      </span>
    ) : null;
  // In no Projet (the run mode's Launch), a repository several Projets hold.
  const ambiguity = mode === "run" ? ambiguousReason : undefined;
  const typedPath = targetRepo.trim() && !isRemoteUrl(targetRepo.trim()) ? [targetRepo.trim()] : [];
  // CORE-205: the fast-forward greyed, with why, when the caller may not move the
  // branch: asked in the Projets holding the repository, as the daemon asks it.
  const repoPath = targetRepo.trim();
  const fastForwardQuestion = useMemo(
    () => ({
      resource: "repository",
      verb: { action: "fast_forward" },
      target: repoPath,
      projects: (projects ?? []).filter((p) => p.members.includes(repoPath)).map((p) => p.id),
    }),
    [repoPath, projects],
  );
  const fastForwardRefused = useRefusal(fastForwardQuestion, repoValid === true && !!repoPath);

  return (
    <>
      {/* Project (ADR-0087): first, it presets the rest. */}
      {showProject ? (
        <FormRow label="Project" htmlFor="launch-project">
          <ProjectCombobox
            value={projectId}
            onChange={chooseProject}
            projects={offeredProjects}
            allowNone={allowNoProject}
            note={projectNote}
            fromRepo={projectFromRepo}
            prefilled={prefillMarked("project")}
          />
          {prefillOrigin && (
            // Shown only: the Run does not keep it (no Provenance).
            <span
              className="d-chip ln-origin"
              title={`${prefillOrigin}\nShown only; not recorded on the Run`}
              data-testid="prefill-origin"
            >
              <Link2 size={11} strokeWidth={1.5} aria-hidden />
              <span className="ln-ellipsis">{prefillOrigin}</span>
            </span>
          )}
        </FormRow>
      ) : (
        noProjectYet && (
          <FormRow label="Project">
            <span className="ln-faint ln-none">
              <Briefcase size={13} strokeWidth={1.5} aria-hidden />
              No project yet
            </span>
            <Button
              size="sm"
              icon={FolderPlus}
              onClick={() => setCreating(true)}
              disabledReason={projectRightsAnswer.why.create}
              data-testid="launch-new-project"
            >
              New project
            </Button>
          </FormRow>
        )
      )}

      {/* Target repository (primary — target_repos[0], #465) */}
      <FormRow label="Repo" htmlFor="target-repo" title="Target repository">
        <div className={prefillMarked("repo") ? "ln-grow ln-prefilled-field" : "ln-grow"} data-prefilled={prefillMarked("repo") || undefined} onFocus={holdRepoFocus}>
          {repoRefusal ? (
            <LockedRepo path={targetRepo} home={home} refusal={repoRefusal} error={repoError ?? outsideProjectReason} />
          ) : (
            <RepoCombobox
              ariaLabel="Target repository"
              inputRef={repoField}
              value={targetRepo}
              onChange={chooseRepo}
              recentRepos={recentRepos}
              repoValid={repoValid}
              repoValidating={repoValidating}
              repoError={repoError}
              explorerStartPath={repoExplorerStartPath}
              browseRefused={rights.browseRefused}
              groups={groups}
              groupsNote={!launchProject && restricted && !searchOnly ? hiddenProjectsNote(rights) : null}
              searchOnly={searchOnly}
              onPick={searchOnly ? pickRepo : undefined}
              noRepo={noRepoOffered ? { chosen: noRepo, onChoose: () => setNoRepo(true) } : undefined}
              home={home}
              // CORE-97: a URL is cloned first, then launched on.
              leading={remoteUrl && !withoutRepo ? <Globe size={13} strokeWidth={1.5} className="ln-field__lead ln-field__lead--url" aria-hidden /> : undefined}
              hint={remoteUrl && !withoutRepo ? <RemoteRepoHint clone={form} home={home} repoField={repoField} /> : undefined}
              badge={isProjectDefault && !withoutRepo ? <DefaultPill of={launchProject.name} testId="project-default-badge" /> : undefined}
              rowBadge={(path, group) => (
                <>
                  {launchProject?.primary_repo === path && group.projectId === launchProject.id && (
                    <DefaultPill of={launchProject.name} />
                  )}
                  {group.projectId && alsoMark(alsoIn(path, group.projectId))}
                </>
              )}
              refusal={
                outsideProjectReason && !remoteUrl ? (
                  <span className="ln-err" data-testid="primary-outside-project">
                    {outsideProjectReason}
                  </span>
                ) : ambiguity && !remoteUrl ? (
                  <span className="ln-err" data-testid="primary-ambiguous">
                    {ambiguity}
                  </span>
                ) : undefined
              }
            />
          )}
          {withoutRepo && <NoRepoNote projectName={launchProject?.name ?? null} reason={noRepoReason} />}
        </div>
      </FormRow>

      {/* Source branch */}
      {repoRows && (
        <FormRow label="Branch" htmlFor="source-branch" title={mode === "trigger" ? "Each fire cuts from this branch" : "Source branch"}>
          {/* #802/ADR-0070: the quick pick renders the held value verbatim, so the
              switch to an unlisted `origin/<x>` is safe. #804: in Trigger mode a
              local branch earns a warning — every fire cuts from its local state. */}
          <div className="ln-branch">
            <SourceBranchField
              purpose={mode === "trigger" ? "trigger" : "run"}
              id="source-branch"
              ariaLabel="Source branch"
              value={sourceBranch}
              onChange={setSourceBranch}
              branches={branches}
              defaultSource={defaultSource}
              loading={branchesLoading}
              fetching={branchesFetching}
              lastFetchAt={lastFetchAt}
              fetchError={branchFetchError}
              unreadRemotes={unreadRemotes}
              onFetch={refetchRemotes}
              onReread={rereadBranches}
              onFastForward={fastForward}
              fastForwardRefused={fastForwardRefused}
              testIdPrefix="source-branch"
            />
          </div>
        </FormRow>
      )}

      {/* The Projet's other repositories (ADR-0087): checkable secondaries,
          read-only by default. */}
      {repoRows && launchProject && projectRepos.length > 0 && (
        <FormRow label="Also" top title={`Other repositories of ${launchProject.name}`} testId="project-repos">
          <div className="ln-secs">
            {projectRepos.map((path) => {
              const index = secondaryRepos.findIndex((r) => r.path.trim() === path);
              const also = alsoMark(alsoIn(path));
              if (index >= 0) {
                return (
                  <SecondaryRepoRow
                    key={path}
                    index={index}
                    repo={secondaryRepos[index]}
                    recentRepos={recentRepos}
                    onChange={updateSecondary}
                    onRemove={removeSecondary}
                    home={home}
                    also={also}
                    fixedBranch={memberBranchOf(launchProject, path)}
                    inProject
                  />
                );
              }
              return (
                <label key={path} className="ln-secrow__line" data-testid="project-repo-unchecked" data-path={path}>
                  <input
                    type="checkbox"
                    checked={false}
                    onChange={() => toggleProjectSecondary(path, true)}
                    aria-label={`Use ${path} as a secondary repository`}
                  />
                  <MidPath path={tildify(path, home)} className="ln-secrow__path" />
                  {also}
                </label>
              );
            })}
            {hasDefaults && (
              <span className="ln-faint ln-defaults" data-testid="project-defaults-note">
                <Info size={12} strokeWidth={1.5} aria-hidden />
                Checked from {launchProject.name}&apos;s defaults (Settings › Projects).
              </span>
            )}
          </div>
        </FormRow>
      )}

      {/* Secondary repositories outside the Projet (#465 / ADR-0042), each row
          self-validating, with its own base branch. */}
      {repoRows &&
        outside.map(({ repo, index }) => (
          <FormRow key={index} label={<span className="ln-faint">+ repo</span>} top title="Secondary repository">
            <div className="ln-grow">
              <SecondaryRepoRow
                index={index}
                repo={repo}
                recentRepos={recentRepos.filter((r) => r !== targetRepo.trim())}
                onChange={updateSecondary}
                onRemove={removeSecondary}
                home={home}
              />
            </div>
          </FormRow>
        ))}
      {/* A repository outside the Projet is read from the disk: search-only, none. */}
      {repoRows && !searchOnly && (
        <FormRow label="">
          <Button
            size="sm"
            tone="ghost"
            icon={Plus}
            className="ln-add"
            onClick={addSecondary}
            title={launchProject ? `Add a repository outside ${launchProject.name}` : "Add a repository"}
            data-testid="add-secondary-repo"
          >
            <span className="ln-ellipsis">{launchProject ? `Repository outside ${launchProject.name}` : "Repository"}</span>
          </Button>
        </FormRow>
      )}

      {creating && (
        <ProjectEditModal
          initialProject={null}
          initialName=""
          initialMemberPaths={typedPath}
          availableRepos={recentRepos}
          projects={projects ?? []}
          home={home}
          browseRefused={rights.browseRefused}
          onClose={() => setCreating(false)}
          onSaved={(project?: Project) => {
            void loadPipelines().then(() => {
              void refreshRights();
              if (project) chooseProject(project.id);
            });
          }}
        />
      )}
    </>
  );
}
