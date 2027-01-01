import { useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import {
  ancestorIds, buildRunTree, filterRunTree, flattenAll, isInArchivedSection, parentIds, pathOnlyIds,
} from "../../model/runTree";
import { runMatchesFilter } from "../../model/runFilter";
import { runMatchesSearch } from "../../model/runListSearch";
import { archivedParentsOf, useArchivedRuns } from "./useArchivedRuns";
import { useRunListFilter } from "./useRunListFilter";
import { loadChildRunsExpanded } from "../../../lib/uiPrefs";
import { isAttributeFilterActive, matchesAttributes } from "../../../shared/extensions/attributes";
import type { Project } from "../../../workspace/model/project";
import { recordedProject } from "../../../workspace/model/projectLookup";
import type { DeletedProject } from "../../../shared/generated/DeletedProject";

/**
 * The Runs list's tree view: the filter and the search, the run tree of the
 * listed Runs, the section Archived the daemon pages, the expand / collapse
 * state and the reveal of the selected run.
 */
export function useRunTreeView(
  runs: RunListEntry[],
  selectedRunId: string | null,
  projects: Project[] = [],
  /** The deleted Projets the Runs still name (CORE-96). */
  deletedProjects: DeletedProject[] = [],
  triggers: { id: string; name: string }[] = [],
  /** The selected Run is archived: the section Archived opens on it. */
  selectedRunArchived = false,
) {
  // ADR-0087 — the Projet recorded on a Run: the list's groups and the
  // filter's Project axis read it alike.
  const projectOfRun = useMemo(
    () => recordedProject(projects, deletedProjects),
    [projects, deletedProjects],
  );
  // CORE-377 — the filter (kept by the browser) and the search. #783: applied
  // to the TREE (a non-matching parent is kept as a path to a matching
  // descendant). The archived Runs are not in `runs`: the daemon filters
  // and pages them (`useArchivedRuns`).
  const filters = useRunListFilter({ runs, triggers, projects, projectOfRun });
  const { runFilter, attributeFilter, projectFilter, filterActive, search, searching } = filters;
  // A filter or a search opens a kept parent on its matching children.
  const narrowed = filterActive || searching;

  // #783 — the run tree, built from ALL the listed runs so a child follows
  // its parent into whatever group the ROOT lands in.
  // CORE-377: an archived parent is not listed; its child's row still links to
  // it, by the name the daemon gives (`parent_name`).
  const archivedParents = useMemo(() => archivedParentsOf(runs), [runs]);
  const fullTree = useMemo(
    () => buildRunTree(runs.filter((r) => !isInArchivedSection(r)), new Set(archivedParents.map((p) => p.run_id))),
    [runs, archivedParents],
  );
  const tree = useMemo(() => {
    if (!isAttributeFilterActive(projectFilter)) return fullTree;
    const byId = new Map(projects.map((p) => [p.id, p]));
    return fullTree.filter((n) => {
      const project = n.run.project_id ? byId.get(n.run.project_id) : undefined;
      return project !== undefined && matchesAttributes(project.attributes, projectFilter);
    });
  }, [fullTree, projects, projectFilter]);
  const { activeTree, pathOnly } = useMemo(() => {
    // The Date axis places its presets from now: re-read at each change of
    // the Runs, which a live list sees often.
    const now = new Date();
    const match = (r: RunListEntry) =>
      runMatchesFilter(r, runFilter, projectOfRun, now) &&
      matchesAttributes(r.attributes, attributeFilter) &&
      runMatchesSearch(r, search);
    const kept = filterRunTree(tree, match);
    // The parents kept as a path alone: no gesture on a whole group takes them.
    return { activeTree: kept, pathOnly: new Set(pathOnlyIds(kept, match)) };
  }, [tree, runFilter, attributeFilter, projectOfRun, search]);

  // #136 — the archived Runs, in their own collapsible section below the
  // active list. Collapsed by default; open on mount when the selected Run is
  // archived (so it is visible on first paint).
  // An archived parent reached by its child's link is archived too.
  const selectedArchivedId =
    selectedRunId != null && (selectedRunArchived || archivedParents.some((p) => p.run_id === selectedRunId))
      ? selectedRunId
      : null;
  const [archivedOpen, setArchivedOpen] = useState(() => selectedArchivedId !== null);
  // Opened by a search alone (below): what the end of that search folds again.
  const [openedBySearch, setOpenedBySearch] = useState(false);
  // The selected Run as the list held it since its selection: archived from
  // there, it stays on screen and the list does not move (CORE-773).
  const [listedSelection, setListedSelection] = useState<string | null>(null);
  const selectionListed =
    selectedRunId !== null && runs.some((r) => r.run_id === selectedRunId && !isInArchivedSection(r));
  if (selectionListed ? listedSelection !== selectedRunId : listedSelection !== null && listedSelection !== selectedRunId)
    setListedSelection(selectionListed ? selectedRunId : null);
  // Auto-expand when the selection *changes* to an archived Run (a link, a
  // notification). React's reset-on-prop pattern fires the reveal once per
  // transition, so a later chevron collapse sticks. Force-open only; never
  // force-close.
  const [prevSelectedArchivedId, setPrevSelectedArchivedId] = useState(selectedArchivedId);
  if (prevSelectedArchivedId !== selectedArchivedId) {
    setPrevSelectedArchivedId(selectedArchivedId);
    if (selectedArchivedId !== null && selectedArchivedId !== listedSelection) {
      setArchivedOpen(true);
      // A Run selected in it keeps it open past the search.
      setOpenedBySearch(false);
    }
  }
  const archived = useArchivedRuns(
    { filter: runFilter, attributes: attributeFilter, projectAttributes: projectFilter, search },
    archivedOpen,
  );
  // A search that finds archived Runs alone opens the section on them, once
  // per such answer: folded by the reader, it stays folded. Opened so, the
  // section folds again when the search ends (Escape): the list is back as the
  // reader left it. Once the reader folds or opens it, it is theirs.
  const onlyArchivedMatch =
    searching && activeTree.length === 0 && archived.upToDate && (archived.total ?? 0) > 0;
  const [prevOnlyArchivedMatch, setPrevOnlyArchivedMatch] = useState(onlyArchivedMatch);
  if (prevOnlyArchivedMatch !== onlyArchivedMatch) {
    setPrevOnlyArchivedMatch(onlyArchivedMatch);
    if (onlyArchivedMatch && !archivedOpen) {
      setArchivedOpen(true);
      setOpenedBySearch(true);
    }
  }
  const [prevSearching, setPrevSearching] = useState(searching);
  if (prevSearching !== searching) {
    setPrevSearching(searching);
    // A Run selected in it, even in this same render, keeps it open.
    if (!searching && openedBySearch && selectedArchivedId === null) {
      setOpenedBySearch(false);
      setArchivedOpen(false);
    }
  }
  const toggleArchived = useCallback((open: SetStateAction<boolean>) => {
    setOpenedBySearch(false);
    setArchivedOpen(open);
  }, []);
  // The daemon filtered them: the section renders them as a tree, in their order.
  const archivedTree = useMemo(
    () => buildRunTree(archived.runs, new Set(runs.map((r) => r.run_id))),
    [archived.runs, runs],
  );
  // The rows a parent link may point at, in either section.
  const runById = useMemo(
    () => new Map([...archivedParents, ...archived.runs, ...runs].map((r) => [r.run_id, r])),
    [archivedParents, archived.runs, runs],
  );
  // Its count: every archived Run the filter and the search keep, loaded or not.
  const archivedCount = archived.total ?? 0;
  // CORE-586: how many of them are an incomplete archive, from the daemon too.
  const archivedIncomplete = archived.incomplete;
  const filteredRuns = useMemo(
    () => [...flattenAll(activeTree), ...archived.runs],
    [activeTree, archived.runs],
  );

  // #783 — expand / collapse state. `sessionDefault` is seeded ONCE from the
  // per-browser preference (Settings › Interface); per-row toggles land in
  // `expandOverrides`, the global button rewrites both. Nothing here is
  // persisted (« bascules par ligne non mémorisées »). While a filter is active
  // a kept parent opens on its matching children unless the user closed it.
  const [sessionDefault, setSessionDefault] = useState(loadChildRunsExpanded);
  const [expandOverrides, setExpandOverrides] = useState<ReadonlyMap<string, boolean>>(
    () => new Map(),
  );
  const isExpanded = (runId: string): boolean =>
    expandOverrides.get(runId) ?? (narrowed ? true : sessionDefault);
  const setExpanded = (runId: string, v: boolean) =>
    setExpandOverrides((m) => new Map(m).set(runId, v));
  const allParentIds = useMemo(
    () => [...parentIds(fullTree), ...parentIds(archivedTree)],
    [fullTree, archivedTree],
  );

  // #725/#783 — reveal the selected run: when the selection CHANGES to a run
  // whose ancestors are collapsed (Orchestration tab, URL, back navigation),
  // open them and scroll the row into view once it exists. A root reached by
  // a parent link (possibly in the other section) is scrolled to as well. Adjusting state
  // during render on a tracked-key change is React's reset-on-prop pattern
  // (cf. `prevSelectedArchivedId` below). The request rides STATE so the row
  // mapper stays ref-free; the effect scrolls once per new request (the value
  // changes with every selection change, so no reset is needed).
  const runsScrollRef = useRef<HTMLDivElement>(null);
  const [scrollRequest, setScrollRequest] = useState<string | null>(null);
  const [prevSelectedRunId, setPrevSelectedRunId] = useState(selectedRunId);
  if (prevSelectedRunId !== selectedRunId) {
    setPrevSelectedRunId(selectedRunId);
    if (selectedRunId !== null) {
      const chain = ancestorIds(runs, selectedRunId);
      if (chain.some((id) => !isExpanded(id))) {
        setExpandOverrides((m) => {
          const next = new Map(m);
          for (const id of chain) next.set(id, true);
          return next;
        });
      }
      setScrollRequest(selectedRunId);
    }
  }
  // An archived row exists once its page arrives: the scroll waits for it,
  // and happens once, so loading the next pages never brings the reader back.
  const scrolledTo = useRef<string | null>(null);
  useEffect(() => {
    if (scrollRequest === null || selectedRunId !== scrollRequest || scrolledTo.current === scrollRequest) return;
    const row = runsScrollRef.current?.querySelector(`[data-run-row="${scrollRequest}"]`);
    if (!row) return;
    row.scrollIntoView?.({ block: "nearest" });
    scrolledTo.current = scrollRequest;
  }, [scrollRequest, selectedRunId, archived.runs]);

  // #783 — the expand/collapse-all button's state, derived from the VISIBLE
  // parents (the archived ones only while the section is open). Neutral: this
  // is not a filter and never summons the clear ✕.
  const visibleParentIds = [
    ...parentIds(activeTree),
    ...(archivedOpen ? parentIds(archivedTree) : []),
  ];
  const allExpanded =
    visibleParentIds.length > 0 ? visibleParentIds.every(isExpanded) : sessionDefault;
  const setAllExpanded = (v: boolean) => {
    setSessionDefault(v);
    // Under an active filter the default is "open", so collapsing must pin
    // every visible parent shut explicitly; expanding just drops the pins.
    setExpandOverrides(
      !v && narrowed ? new Map(visibleParentIds.map((id) => [id, false])) : new Map(),
    );
  };

  return {
    ...filters,
    projectOfRun,
    activeTree,
    pathOnly,
    archivedTree,
    filteredRuns,
    runById,
    isExpanded,
    setExpanded,
    allParentIds,
    runsScrollRef,
    archivedCount,
    archivedIncomplete,
    archivedOpen,
    setArchivedOpen: toggleArchived,
    archived,
    allExpanded,
    setAllExpanded,
  };
}
