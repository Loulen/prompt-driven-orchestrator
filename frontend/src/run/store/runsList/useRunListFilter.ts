import { useCallback, useEffect, useMemo, useState } from "react";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { isAttributeFilterActive, type Attributes } from "../../../shared/extensions/attributes";
import { useEditStore } from "../../../pipeline/store/editStore";
import type { Project } from "../../../workspace/model/project";
import {
  EMPTY_RUN_FILTER,
  activeFilterCount,
  isFilterActive,
  knownFilter,
  runFilterOptions,
  type ProjectOfRun,
  type RunFilterValue,
} from "../../model/runFilter";
import { loadKeptRunFilter, saveKeptRunFilter } from "../../model/keptRunFilter";
import { isSearching } from "../../model/runListSearch";
import { useListedSessions } from "./useListedSessions";

/**
 * The Filtre de la liste des Runs and the Recherche de Runs (CONTEXT.md,
 * CORE-377). The filter is kept by the browser but its Date
 * (`keptRunFilter.ts`); a value no option offers any more (a Projet deleted,
 * a Pipeline gone) is ignored, not applied. The search is never kept.
 */
export function useRunListFilter({
  runs,
  triggers,
  projects,
  projectOfRun,
}: {
  runs: RunListEntry[];
  triggers: { id: string; name: string }[];
  projects: Project[];
  projectOfRun: ProjectOfRun;
}) {
  // #336 — client-side run filters, AND across the axes; CORE-377: several
  // values on an axis, kept by the browser.
  const [kept] = useState(loadKeptRunFilter);
  const [runFilter, setRunFilter] = useState<RunFilterValue>(kept.filter);
  // ADR-0081 — the attribute filter an extension's list filter sets: kept on
  // the same tree, with the same AND semantics.
  const [attributeFilter, setAttributeFilter] = useState<Attributes>(kept.attributes);
  // ADR-0081 (#31) — the `projects/filter` of the list: it keeps the Runs whose
  // root belongs to a Projet carrying every attribute asked for.
  const [projectFilter, setProjectFilter] = useState<Attributes>(kept.projectAttributes);
  useEffect(() => {
    saveKeptRunFilter({ filter: runFilter, attributes: attributeFilter, projectAttributes: projectFilter });
  }, [runFilter, attributeFilter, projectFilter]);

  const listedRuns = useListedSessions(runs, runFilter.sessions);

  // The choices of each axis: the Runs listed, and what the instance knows
  // beside them (the archived Runs are not loaded).
  const pipelines = useEditStore((s) => s.pipelines);
  const options = useMemo(
    () =>
      runFilterOptions(listedRuns, triggers, projectOfRun, {
        projects,
        pipelines: pipelines.map((p) => p.name).filter((n): n is string => !!n),
        triggers: true,
      }),
    [listedRuns, triggers, projectOfRun, projects, pipelines],
  );
  const effectiveFilter = useMemo(() => knownFilter(runFilter, options), [runFilter, options]);

  const [search, setSearch] = useState("");
  const [searchOpen, setSearchOpen] = useState(false);
  const closeSearch = useCallback(() => {
    setSearch("");
    setSearchOpen(false);
  }, []);

  const filterActive =
    isFilterActive(effectiveFilter) ||
    isAttributeFilterActive(attributeFilter) ||
    isAttributeFilterActive(projectFilter);
  const searching = isSearching(search);
  /** Every filter off: the axes, the date and the extensions' attributes. */
  const clearFilters = useCallback(() => {
    setRunFilter(EMPTY_RUN_FILTER);
    setAttributeFilter({});
    setProjectFilter({});
  }, []);
  /** The empty list's way out: no filter, no search. */
  const clearFilterAndSearch = useCallback(() => {
    clearFilters();
    closeSearch();
  }, [clearFilters, closeSearch]);

  return {
    /** `runs`, with the Runs de session once the filter shows them. */
    listedRuns,
    runFilter: effectiveFilter,
    setRunFilter,
    attributeFilter,
    setAttributeFilter,
    projectFilter,
    setProjectFilter,
    filterOptions: options,
    /** The funnel's badge: the axes in force. */
    filterCount: activeFilterCount(effectiveFilter, attributeFilter, projectFilter),
    filterActive,
    clearFilters,
    search,
    setSearch,
    searchOpen,
    setSearchOpen,
    closeSearch,
    searching,
    clearFilterAndSearch,
  };
}
