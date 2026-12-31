import type { RunListEntry } from "../../shared/generated/RunListEntry";
import type { ProjectRef } from "../../lib/groupByRepo";
import { ANY_TIME, runMatchesDate, type RunDateFilter } from "./runDateFilter";
import { SESSIONS_HIDDEN, keepsSession, type SessionsShown } from "./listedSessions";

/* #336 — the client-side filter model for the Runs list. Option sets are
   derived from the runs themselves, so runs of renamed or deleted
   pipelines/triggers stay filterable, plus what the instance knows (its
   Projets, Pipelines and Triggers, CORE-377), since the archived Runs are not
   loaded. The daemon ships every axis on `GET /runs` (`effective_repo`,
   `pipeline_name`, `triggered_by`): the loaded Runs are filtered here, the
   archived ones by the daemon, on the same keys (`runListQuery.ts`).

   This lives in its own module (#345) so the menu only exports a
   component: the non-component exports below (an object constant and a
   function) would otherwise break React Fast Refresh
   (`react-refresh/only-export-components`), mirroring the `highlightYaml`
   → `yamlHighlight.tsx` split. */

/** Sentinel filter values for rows whose axis key is absent/empty. */
export const MANUAL_TRIGGER = "__manual__";
export const NONE = "__none__";
/** The « Launched by » axis: any Trigger, any External source (a Provenance). */
export const ANY_TRIGGER = "__trigger__";
export const ANY_SOURCE = "__source__";
/** The prefix of one External source's value: `__source__:<extension>:<label>`. */
const SOURCE_PREFIX = `${ANY_SOURCE}:`;

/**
 * The Filtre de la liste des Runs (CONTEXT.md). Project, Pipeline and
 * Launched by take several values: a Run passes on any value of an axis (OR),
 * and on every axis (AND); an empty axis narrows nothing. The daemon reads
 * the same keys for the archived Runs (`runListQuery.ts`).
 */
export interface RunFilterValue {
  /** {@link projectKey}s: the Projet recorded on the Run, else its repo. */
  projects: string[];
  pipelines: string[];
  /** The « Launched by » axis: MANUAL_TRIGGER (by hand), ANY_TRIGGER, a
   *  trigger id, ANY_SOURCE, or one External source ({@link launchKey}). */
  launchers: string[];
  /** The Date axis (`runDateFilter.ts`): Active / Started over a range. */
  date: RunDateFilter;
  /** Whether the Runs de session show (`listedSessions.ts`): not by default. */
  sessions: SessionsShown;
}

/* #783 — the #725 `showOrchestrated` axis is gone: children are no longer a
   filterable population but rows nested under their parent (`lib/runTree.ts`),
   and the expand/collapse-all button of the header is NOT a filter (never
   part of `isFilterActive`). */
export const EMPTY_RUN_FILTER: RunFilterValue = {
  projects: [],
  pipelines: [],
  launchers: [],
  date: ANY_TIME,
  sessions: SESSIONS_HIDDEN,
};

/** The filter key for a run on each axis (empty/missing values bucket to a sentinel). */
export function repoKey(r: RunListEntry): string {
  return r.effective_repo && r.effective_repo.length > 0 ? r.effective_repo : NONE;
}
/** The Projet recorded on a Run (ADR-0087), as the list groups it. */
export type ProjectOfRun = (projectId: string | null | undefined) => ProjectRef | null;

const NO_PROJECT_KNOWN: ProjectOfRun = () => null;

/**
 * The filter key on the Project axis, the same buckets as the list's groups:
 * `project:<id>` for a Run launched in a Projet that still exists, else the
 * Run's repo ({@link repoKey}) — a repo in several Projets never mixes them.
 */
export function projectKey(r: RunListEntry, projectOf: ProjectOfRun = NO_PROJECT_KNOWN): string {
  const project = projectOf(r.project_id);
  return project ? `project:${project.id}` : repoKey(r);
}
export function pipelineKey(r: RunListEntry): string {
  // A Run de session executes no Pipeline a person knows.
  if (r.session) return NONE;
  const name = r.pipeline_name ?? "";
  return name.trim().length > 0 ? name : NONE;
}
/** The « Launched by » key of a Run: its External source, else its Trigger, else by hand. */
export function launchKey(r: RunListEntry): string {
  if (r.provenance) return `${SOURCE_PREFIX}${r.provenance.extension}:${r.provenance.label}`;
  return r.triggered_by ?? MANUAL_TRIGGER;
}

/** Whether `r` was launched as the « Launched by » value `value` says. */
function launchedBy(r: RunListEntry, value: string): boolean {
  if (value === ANY_TRIGGER) return !!r.triggered_by;
  if (value === ANY_SOURCE) return !!r.provenance;
  return launchKey(r) === value;
}

/**
 * AND predicate over the axes, OR within one; an empty axis means
 * "All", a Date axis with no range "any time" (`now` places its presets). On
 * the tree (#783) this is the per-run match: `filterRunTree` keeps a
 * non-matching parent as long as a descendant matches.
 */
export function runMatchesFilter(
  r: RunListEntry,
  f: RunFilterValue,
  projectOf: ProjectOfRun = NO_PROJECT_KNOWN,
  now: Date = new Date(),
): boolean {
  if (!keepsSession(f.sessions, r)) return false;
  if (f.projects.length > 0 && !f.projects.includes(projectKey(r, projectOf))) return false;
  if (f.pipelines.length > 0 && !f.pipelines.includes(pipelineKey(r))) return false;
  if (f.launchers.length > 0 && !f.launchers.some((v) => launchedBy(r, v))) return false;
  return runMatchesDate(r, f.date, now);
}

/**
 * True when at least one axis narrows the list — the condition for the empty
 * state's « Clear filters ».
 */
export function isFilterActive(f: RunFilterValue): boolean {
  return activeAxes(f) > 0;
}

function activeAxes(f: RunFilterValue): number {
  return [
    f.projects.length > 0,
    f.pipelines.length > 0,
    f.launchers.length > 0,
    f.date.range !== null,
    f.sessions !== SESSIONS_HIDDEN,
  ].filter(Boolean).length;
}

/** The number of filters in force, the funnel's badge: each axis set
 *  (whatever its number of values), a date range, each extension attribute
 *  (of the Run, of its Projet). */
export function activeFilterCount(f: RunFilterValue, ...attributes: object[]): number {
  return attributes.reduce((n, a) => n + Object.keys(a).length, activeAxes(f));
}

/**
 * The filter without the values the options no longer offer: a Projet
 * deleted, a Pipeline or a Trigger gone, kept by the browser. They are
 * ignored, never a list emptied by a value no one can pick any more.
 */
export function knownFilter(f: RunFilterValue, options: RunFilterOptions): RunFilterValue {
  const known = (values: string[], offered: RunFilterOption[], unknowable: (v: string) => boolean = () => false) => {
    const kept = values.filter((v) => unknowable(v) || offered.some((o) => o.value === v));
    return kept.length === values.length ? values : kept;
  };
  // A Projet, a Pipeline, a Trigger the instance knows are offered even
  // without a loaded Run; a repository or an External source may only be
  // carried by archived Runs (not loaded): those are kept.
  const projects = known(f.projects, options.project, (v) => !v.startsWith("project:"));
  const pipelines = known(f.pipelines, options.pipeline);
  const launchers = known(f.launchers, options.trigger, (v) => v.startsWith(ANY_SOURCE));
  if (projects === f.projects && pipelines === f.pipelines && launchers === f.launchers) return f;
  return { ...f, projects, pipelines, launchers };
}

export interface RunFilterOption {
  value: string;
  label: string;
  /** The caps header it is listed under. */
  group?: string;
  /** Right-aligned meta: the number of Runs of an External source. */
  hint?: string;
  title?: string;
}

/**
 * What the instance knows beside the Runs it lists: its Projets, the
 * Pipelines of its library and (`triggers`) whether to offer every Trigger.
 * The archived Runs are not loaded: a filter on a Pipeline whose Runs are all
 * archived stays offered, and kept.
 */
export interface KnownFilterValues {
  projects: { id: string; name: string }[];
  pipelines: string[];
  triggers: boolean;
}

const NO_KNOWN_VALUES: KnownFilterValues = { projects: [], pipelines: [], triggers: false };

/** The choices of each axis, read off the Runs themselves. */
export interface RunFilterOptions {
  project: RunFilterOption[];
  pipeline: RunFilterOption[];
  trigger: RunFilterOption[];
}

function uniqueSorted(values: string[]): string[] {
  return [...new Set(values)].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
}

/** Basename of a repo path, for a compact option label. */
function repoLabel(path: string): string {
  if (path === NONE) return "(no project)";
  const segs = path.split("/").filter((s) => s.length > 0);
  return segs.length ? segs[segs.length - 1] : path;
}

/**
 * The options of the three single-value axes. The Project axis offers the
 * list's groups: each Projet by name, then each repo of a Run in none. The
 * « Launched by » axis offers « By hand » when a Run was launched by hand,
 * « A trigger » and each trigger (by name, a deleted one by its id) when a
 * Trigger launched one, « An external source » and each of them (its label,
 * its number of Runs) when an extension created one with a Provenance.
 */
export function runFilterOptions(
  runs: RunListEntry[],
  triggers: { id: string; name: string }[],
  projectOf: ProjectOfRun = NO_PROJECT_KNOWN,
  known: KnownFilterValues = NO_KNOWN_VALUES,
): RunFilterOptions {
  const projectNames = new Map<string, string>();
  for (const r of runs) {
    const project = projectOf(r.project_id);
    if (project) projectNames.set(projectKey(r, projectOf), project.name);
  }
  for (const p of known.projects) projectNames.set(`project:${p.id}`, p.name);
  const project = uniqueSorted([...runs.map((r) => projectKey(r, projectOf)), ...projectNames.keys()])
    .map((v) => ({ value: v, label: projectNames.get(v) ?? repoLabel(v) }))
    .sort((a, b) => {
      const pa = projectNames.has(a.value);
      const pb = projectNames.has(b.value);
      if (pa !== pb) return pa ? -1 : 1;
      return a.label.localeCompare(b.label);
    });
  const pipeline = uniqueSorted([
    ...runs.filter((r) => !r.session).map(pipelineKey),
    ...known.pipelines,
  ]).map((v) => ({
    value: v,
    label: v === NONE ? "(unnamed)" : v,
  }));
  return { project, pipeline, trigger: launchOptions(runs, triggers, known.triggers) };
}

/** The « Launched by » options (see {@link runFilterOptions}); `offerAll`
 *  offers every Trigger, and « By hand », whatever the Runs. */
function launchOptions(
  runs: RunListEntry[],
  triggers: { id: string; name: string }[],
  offerAll: boolean,
): RunFilterOption[] {
  const options: RunFilterOption[] = [];
  if (offerAll || runs.some((r) => !r.provenance && !r.triggered_by)) {
    options.push({ value: MANUAL_TRIGGER, label: "By hand" });
  }
  const triggerIds = uniqueSorted([
    ...runs.filter((r) => !r.provenance && r.triggered_by).map((r) => r.triggered_by!),
    ...(offerAll ? triggers.map((t) => t.id) : []),
  ]);
  if (triggerIds.length > 0) {
    options.push({ value: ANY_TRIGGER, label: "A trigger" });
    for (const id of triggerIds) {
      options.push({ value: id, label: triggers.find((t) => t.id === id)?.name ?? id, group: "Triggers" });
    }
  }
  const sources = new Map<string, { label: string; extension: string; count: number }>();
  for (const r of runs) {
    if (!r.provenance) continue;
    const key = launchKey(r);
    const seen = sources.get(key);
    if (seen) seen.count += 1;
    else sources.set(key, { label: r.provenance.label, extension: r.provenance.extension, count: 1 });
  }
  if (sources.size > 0) {
    options.push({ value: ANY_SOURCE, label: "An external source" });
    const sorted = [...sources.entries()].sort(([, a], [, b]) => a.label.localeCompare(b.label));
    for (const [value, source] of sorted) {
      options.push({
        value,
        label: source.label,
        group: "External sources",
        hint: String(source.count),
        title: `${source.label} (${source.extension})`,
      });
    }
  }
  return options;
}
