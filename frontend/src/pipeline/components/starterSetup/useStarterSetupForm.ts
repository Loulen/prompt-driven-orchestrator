import { useCallback, useEffect, useMemo, useState } from "react";
import { addProjectMember, fetchProjects } from "../../../workspace/api/projects";
import type { Project } from "../../../workspace/model/project";
import { memberBranchOf } from "../../../workspace/model/project";
import { pickDefaultBranch } from "../../../workspace/model/branchSelect";
import { useBranchList } from "../../../workspace/store/useBranchList";
import { useProjectRights } from "../../../workspace/store/useProjectRights";
import { offeredProjects } from "../../../run/model/launchProject";
import { useRunCreationRightsStore } from "../../../run/store/runCreationRightsStore";
import { useEditStore } from "../../store/editStore";
import { setUpStarterPipelines } from "../../api/starterSetup";
import { defaultPrimary, existingStarters, setUpHold } from "../../model/starterPipelines";

/**
 * The state of the « Set up starter pipelines » window: the Projets offered
 * (as New Run offers them, a single one preselected), the primary repository
 * of the one chosen and its branches (the default source preselected), why
 * « Set up » is held, the starter pipelines already imported, and the launch.
 * A Projet without repository gets a local folder from here. The Projets are
 * read again when the browser window comes back: a repository added elsewhere
 * (`pdo project member add`) shows without reopening the window.
 */
export function useStarterSetupForm(onCreated: (runId: string) => void) {
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [projectId, setProjectId] = useState<string | null>(null);
  const rights = useRunCreationRightsStore((s) => s.rights);
  const refreshRights = useRunCreationRightsStore((s) => s.refresh);
  const offered = useMemo(() => (projects ? offeredProjects(rights, projects) : []), [rights, projects]);
  const project = offered.find((p) => p.id === projectId) ?? null;
  const projectRights = useProjectRights(projects ?? [], projects !== null);

  // A failed read is no « No project yet »: the window says it, and offers no Projet to create twice.
  const [unreadable, setUnreadable] = useState<string | null>(null);
  const reload = useCallback(async () => {
    try {
      const list = await fetchProjects();
      setProjects(list);
      setUnreadable(null);
      return list;
    } catch (e) {
      setUnreadable(e instanceof Error ? e.message : String(e));
      return null;
    }
  }, []);
  useEffect(() => {
    // `focus` and `visibilitychange` come together on a tab switch: one read.
    let reading = false;
    const again = () => {
      if (reading || document.visibilityState !== "visible") return;
      reading = true;
      void reload()
        .then((list) => list && refreshRights(list))
        .finally(() => (reading = false));
    };
    window.addEventListener("focus", again);
    document.addEventListener("visibilitychange", again);
    return () => {
      window.removeEventListener("focus", again);
      document.removeEventListener("visibilitychange", again);
    };
  }, [reload, refreshRights]);
  useEffect(() => {
    fetchProjects().then(
      (list) => {
        setProjects(list);
        const shown = offeredProjects(useRunCreationRightsStore.getState().rights, list);
        if (shown.length === 1) setProjectId((held) => held ?? shown[0].id);
      },
      (e: unknown) => setUnreadable(e instanceof Error ? e.message : String(e)),
    );
  }, []);

  // The primary repository of the Projet chosen, and the branch it fixes for it.
  const primary = defaultPrimary(project);
  const fixed = primary ? memberBranchOf(project, primary) : undefined;
  const branchList = useBranchList();
  const { load, clear } = branchList;
  const [sourceBranch, setSourceBranch] = useState("");
  // What the branches on screen were read for: until then, they are being read.
  const readingFor = primary ? `${primary}\n${fixed ?? ""}` : null;
  const [readFor, setReadFor] = useState<string | null>(null);
  useEffect(() => {
    if (!primary || readingFor === null) {
      clear();
      return;
    }
    let current = true;
    void load(primary, fixed).then((list) => {
      if (!current) return;
      setSourceBranch(list ? (pickDefaultBranch(list.branches, list.default_source) ?? "") : "");
      setReadFor(readingFor);
    });
    return () => {
      current = false;
    };
  }, [primary, fixed, readingFor, load, clear]);

  const hold = setUpHold({
    projectCount: projects?.length ?? null,
    offeredCount: offered.length,
    project,
    readingBranches: readingFor !== null && readFor !== readingFor,
  });
  const pipelines = useEditStore((s) => s.pipelines);
  const existing = useMemo(() => existingStarters(pipelines), [pipelines]);

  // A Projet created from the window is chosen, then the focus moves to « Set up ».
  const [focusSetUp, setFocusSetUp] = useState(false);
  const created = async (made?: Project) => {
    const list = await reload();
    if (list) await refreshRights(list);
    if (made) {
      setProjectId(made.id);
      setFocusSetUp(true);
    }
  };

  // A local folder (validated by its button) becomes a member of a Projet without repository.
  const [repositoryFailure, setRepositoryFailure] = useState<string | null>(null);
  const addLocalFolder = async (path: string) => {
    if (!project) return;
    await addProjectMember(project.id, path);
    await created(project);
  };

  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const submit = () => {
    if (hold !== null || pending || !project) return;
    setPending(true);
    setFailure(null);
    setUpStarterPipelines({ project_id: project.id, source_branch: sourceBranch || null }).then(
      ({ run_id }) => onCreated(run_id),
      (e: unknown) => {
        setPending(false);
        setFailure(e instanceof Error ? e.message : String(e));
      },
    );
  };

  return {
    projects,
    unreadable,
    offered,
    projectId,
    chooseProject: (id: string | null) => {
      setProjectId(id);
      setFailure(null);
    },
    project,
    primary,
    // Why the caller may not create a Projet, else absent.
    createProjectRefused: projectRights.why.create,
    // Why the caller may not read the disk, else absent.
    browseRefused: projectRights.why.browse,
    // Why the caller may not add a repository to the Projet chosen, else absent.
    addRepositoryRefused: projectRights.why.browse ?? (project ? projectRights.why.update.get(project.id) : undefined),
    addLocalFolder,
    repositoryFailure,
    setRepositoryFailure,
    created,
    branchList,
    sourceBranch,
    setSourceBranch,
    hold,
    existing,
    focusSetUp,
    focusedSetUp: () => setFocusSetUp(false),
    pending,
    failure,
    submit,
  };
}

export type StarterSetupForm = ReturnType<typeof useStarterSetupForm>;
