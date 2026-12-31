import { useCallback, useEffect, useMemo, useRef } from "react";
import { prefillOf, type OpenIntent } from "../../model/openIntent";
import {
  ambiguousRepository,
  initialProject,
  launchesInProject,
  offeredProjects,
  offersNoProject,
  projectDefaultSecondaries,
  projectOfChosenRepo,
  projectsHolding,
  projectSecondaries,
  readLastProject,
  writeLastProject,
} from "../../model/launchProject";
import { hiddenProjectsNote, searchesOnly } from "../../model/runCreationRights";
import type { RepoChoiceGroup } from "../../../workspace/components/RepoCombobox";
import { useRunCreationRightsStore } from "../runCreationRightsStore";
import type { NewRunState } from "./useNewRunState";

/**
 * The Projet of New Run / Trigger (ADR-0087): which ones are offered, the one
 * the form opens on (the one an extension opened it with, if offered; else the
 * last one chosen in this browser, else the first one offered), and what
 * choosing one does — its default primary repository is
 * preselected with the repositories it includes by default checked, in their
 * mode (CONTEXT.md § *Rôle de dépôt*), and the secondaries of the Projet left
 * are dropped. A repository given by the caller (a prefill) keeps the lead:
 * then no default is checked. So does the one a person chose while the Projets
 * or the Droits were on their way: the Projet follows it.
 *
 * Search-only (the caller may not read the disk), the Projet follows the
 * repository: the form opens on the Projet last chosen, else on none; a
 * repository picked under a Projet sets it (« set from the repo »), and
 * choosing a Projet keeps the repository only if it is one of its own.
 *
 * `repoLocked` (the caller may not change the repository): choosing a Projet
 * always keeps it, and the form says when the Projet does not hold it.
 */
export function useLaunchProject(open: boolean, openIntent: OpenIntent, s: NewRunState, repoLocked = false) {
  const rights = useRunCreationRightsStore((st) => st.rights);
  const rightsProjects = useRunCreationRightsStore((st) => st.projects);
  const {
    projects, projectId, setProjectId, projectChosen, setProjectChosen, targetRepo,
    handleRepoChange, repoChosen, chooseRepo, setSecondaryRepos, setFromRepo, setSetFromRepo,
  } = s;
  const seeded = useRef(false);
  const searchOnly = searchesOnly(rights);

  // The Projets of the form: those the daemon listed, as the Droits allow.
  const offered = useMemo(
    () => offeredProjects(rights, projects ?? rightsProjects),
    [rights, projects, rightsProjects],
  );
  const allowNone = offersNoProject(rights);
  const project = useMemo(
    () => (projectId ? (offered.find((p) => p.id === projectId) ?? null) : null),
    [offered, projectId],
  );

  // The secondaries of `prev` the Projet left did not check, then — on its
  // default primary — the repositories `next` includes by default.
  const withDefaults = useCallback(
    (next: string | null, onDefaultPrimary: boolean) => {
      const defaults = onDefaultPrimary ? projectDefaultSecondaries(offered.find((p) => p.id === next) ?? null) : [];
      setSecondaryRepos((prev) => {
        const kept = prev.filter((r) => !r.fromProject);
        const added = defaults
          .filter((repo) => !kept.some((r) => r.path.trim() === repo.path))
          .map((repo) => ({ path: repo.path, baseBranch: "", valid: null, readOnly: repo.readOnly, fromProject: true }));
        return added.length === 0 && kept.length === prev.length ? prev : [...kept, ...added];
      });
    },
    [offered, setSecondaryRepos],
  );

  // Switch to `next`: its default primary repository with the repositories it
  // includes by default, and none of the secondaries the Projet left offered.
  const apply = useCallback(
    (next: string | null, keepPrimary = false) => {
      setProjectId(next);
      setSetFromRepo(null);
      const primary = next ? offered.find((p) => p.id === next)?.primary_repo : undefined;
      withDefaults(next, Boolean(primary) && !keepPrimary);
      if (primary && !keepPrimary) handleRepoChange(primary);
    },
    [offered, setProjectId, setSetFromRepo, withDefaults, handleRepoChange],
  );

  const chooseProject = useCallback(
    (next: string | null) => {
      setProjectChosen(true);
      writeLastProject(next);
      if (!searchOnly) {
        apply(next, repoLocked);
        return;
      }
      // Search-only: the repository stays if it is the Projet's, else is emptied.
      const chosen = next ? (offered.find((p) => p.id === next) ?? null) : null;
      apply(next, true);
      if (!repoLocked && (!chosen || !launchesInProject(chosen, targetRepo))) handleRepoChange("");
    },
    [apply, setProjectChosen, searchOnly, offered, targetRepo, handleRepoChange, repoLocked],
  );

  // A repository picked under a Projet's group is picked in that Projet.
  const pickRepo = useCallback(
    (path: string, group: RepoChoiceGroup) => {
      const next = group.projectId;
      if (next && next !== projectId) {
        setProjectChosen(true);
        writeLastProject(next);
        apply(next, true);
        setSetFromRepo(next);
      }
      // Search-only, the Projet's primary picked brings its defaults along.
      const holder = next ?? projectId;
      if (holder && offered.find((p) => p.id === holder)?.primary_repo === path) withDefaults(holder, true);
      chooseRepo(path);
    },
    [apply, withDefaults, offered, projectId, setProjectChosen, setSetFromRepo, chooseRepo],
  );

  // The Projet the form opens on, once the Projets are known. A fresh open
  // only: an edited Trigger comes with its own (`useOpenIntentSeeding`). The
  // Droits answering later may take the default back, never a choice.
  useEffect(() => {
    if (!open) {
      seeded.current = false;
      return;
    }
    if (openIntent.kind === "edit-trigger" || projects === null) return;
    // Search-only, no Projet is the form before a repository is picked.
    const stillOffered = projectId === null ? allowNone || searchOnly : offered.some((p) => p.id === projectId);
    if (seeded.current && (projectChosen || stillOffered)) return;
    seeded.current = true;
    // API 0.22: the Projet an extension opened the form with, if offered, else
    // the first offered one holding its primary repository; its repositories,
    // if any, stay the form's.
    const prefill = prefillOf(openIntent);
    const wanted = prefill?.project;
    const primary = prefill?.repositories?.[0];
    const byDefault =
      wanted && offered.some((p) => p.id === wanted)
        ? wanted
        : ((primary ? offered.find((p) => p.members.includes(primary))?.id : undefined) ??
          initialProject(offered, rights, readLastProject(), searchOnly));
    const initial = repoChosen ? projectOfChosenRepo(offered, targetRepo, projectId, byDefault) : byDefault;
    // The repository chosen set the Projet, as a pick under it does: the next
    // opening starts there.
    if (initial !== byDefault) writeLastProject(initial);
    const keepPrimary =
      primary !== undefined ||
      (repoChosen && offered.find((p) => p.id === initial)?.primary_repo !== targetRepo.trim());
    if (initial !== projectId || !stillOffered) apply(initial, keepPrimary);
    else if (initial) {
      // Reopened on the same Projet: its default primary still leads.
      const primary = offered.find((p) => p.id === initial)?.primary_repo;
      if (primary && !keepPrimary && !targetRepo.trim()) {
        withDefaults(initial, true);
        handleRepoChange(primary);
      }
    }
  }, [open, openIntent, projects, offered, rights, allowNone, searchOnly, projectId, projectChosen, repoChosen, apply, withDefaults, targetRepo, handleRepoChange]);

  // Search-only, the Projet follows a repository the form put in the field
  // (its prefill): the one offered Projet holding it, unless the form's
  // already does. Held by several, the caller picks (the form says why);
  // a Projet the form does not offer (an edited Trigger's) stays.
  useEffect(() => {
    if (!open || !searchOnly || !targetRepo.trim()) return;
    if (projectId !== null && (project === null || launchesInProject(project, targetRepo))) return;
    const holders = projectsHolding(offered, targetRepo);
    if (holders.length !== 1) return;
    const holder = holders[0];
    apply(holder.id, true);
    setSetFromRepo(holder.id);
  }, [open, searchOnly, targetRepo, projectId, project, offered, apply, setSetFromRepo]);

  // A secondary that became the primary is no longer a secondary.
  useEffect(() => {
    const primary = targetRepo.trim();
    if (!primary) return;
    setSecondaryRepos((prev) =>
      prev.some((r) => r.path.trim() === primary)
        ? prev.filter((r) => r.path.trim() !== primary)
        : prev,
    );
  }, [targetRepo, setSecondaryRepos]);

  const otherRepos = useMemo(() => projectSecondaries(project, targetRepo), [project, targetRepo]);
  const primaryInProject = launchesInProject(project, targetRepo);
  // In no Projet, a repository several Projets hold is refused by the daemon:
  // the form says it first, with the same sentence.
  const holders = projectId === null ? projectsHolding(projects ?? rightsProjects, targetRepo) : [];
  const ambiguousReason = holders.length > 1 ? ambiguousRepository(holders.map((p) => p.name)) : undefined;

  return {
    offeredProjects: offered,
    allowNoProject: allowNone,
    launchProject: project,
    // CORE-382: the Projet the daemon launches the Run in: the one named, else
    // the one Projet holding the repository (ADR-0087), else none.
    runProjectId: projectId ?? (holders.length === 1 ? holders[0].id : null),
    projectNote: hiddenProjectsNote(rights),
    chooseProject,
    projectRepos: otherRepos,
    primaryInProject,
    ambiguousReason,
    searchOnly,
    pickRepo,
    projectFromRepo: setFromRepo !== null && setFromRepo === projectId,
  };
}
