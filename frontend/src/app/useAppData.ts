import { useCallback, useEffect, useState } from "react";
import { keepSame } from "../shared/lib/keepSame";
import { preloadViews } from "../shared/lib/lazyView";
import { fetchArchivedRuns, fetchRuns } from "../run/api/runs";
import { fetchDeletedProjects, fetchProjects } from "../workspace/api/projects";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { Project } from "../workspace/model/project";
import type { DeletedProject } from "../shared/generated/DeletedProject";

// The instance-wide lists the app shell holds: the Runs and the Projets.

export function useRuns() {
  const [runs, setRuns] = useState<RunListEntry[]>([]);
  // #823: « no Run at all » is half of the welcome-modal rule, and an empty array
  // before the first fetch means exactly the same thing as a Run-less instance.
  // Without this flag the modal would flash on every load, everywhere.
  const [loaded, setLoaded] = useState(false);
  const [archivedOnly, setArchivedOnly] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const listed = await fetchRuns();
      // CORE-377: the list leaves the archived Runs out; an instance whose
      // Runs are all archived is not a Run-less one (the welcome modal).
      if (listed.length === 0) setArchivedOnly((await fetchArchivedRuns("archived=only&limit=0")).total > 0);
      setRuns((held) => keepSame(held, listed, (r) => r.run_id));
      setLoaded(true);
    } catch {
      // ignore
    }
  }, []);

  // The list is on screen: the views the first gestures open load behind it.
  useEffect(() => {
    if (loaded) preloadViews();
  }, [loaded]);

  return { runs, runsLoaded: loaded, anyRun: runs.length > 0 || archivedOnly, refresh };
}

// #552 — Projets, hydrated on mount and refreshed on a `project_changed` WS push
// (the daemon broadcasts one on every project mutation). Mirror of useTriggers.
// CORE-5: each new list is also asked where a Run may be created.
export function useProjects() {
  const [projects, setProjects] = useState<Project[]>([]);
  // CORE-96: the deleted Projets, which the Runs launched in them keep.
  const [deleted, setDeleted] = useState<DeletedProject[]>([]);

  const refresh = useCallback(async () => {
    try {
      const fetched = await fetchProjects();
      setProjects((held) => keepSame(held, fetched, (p) => p.id));
      void useRunCreationRightsStore.getState().refresh(fetched);
    } catch {
      // ignore
    }
    try {
      const gone = await fetchDeletedProjects();
      setDeleted((held) => keepSame(held, gone));
    } catch {
      // keep the last list: a Run of a Projet not listed falls back to its repository
    }
  }, []);

  return { projects, deleted, refresh };
}
