import type { Attributes } from "../../shared/extensions/attributes";
import { sessionsShownOf } from "./listedSessions";
import { EMPTY_RUN_FILTER, type RunFilterValue } from "./runFilter";

/**
 * CORE-377 — the Filtre de la liste des Runs, kept by the browser (CONTEXT.md):
 * a reload, a new tab or a return from Settings find it as it was. The Date is
 * not kept: its presets roll from the day, and a forgotten « Today » would
 * hide yesterday's Runs tomorrow. The Recherche de Runs is never kept.
 *
 * Same discipline as `lib/uiPrefs.ts` (the `pdo.*` namespace): a disabled or
 * full store degrades to the session; what does not read is the empty filter.
 */
const KEY = "pdo.runs.filter";

/** Every filter of the list but the Date. */
export interface KeptRunFilter {
  filter: RunFilterValue;
  /** The extensions' filter on the Runs' attributes (`runs/filter`). */
  attributes: Attributes;
  /** The extensions' filter on their Projet's attributes (`projects/filter`). */
  projectAttributes: Attributes;
}

export const NOTHING_KEPT: KeptRunFilter = {
  filter: EMPTY_RUN_FILTER,
  attributes: {},
  projectAttributes: {},
};

function strings(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
}

function attributes(v: unknown): Attributes {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return {};
  return Object.fromEntries(Object.entries(v).filter(([, x]) => typeof x === "string")) as Attributes;
}

export function loadKeptRunFilter(): KeptRunFilter {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw == null) return NOTHING_KEPT;
    const v = JSON.parse(raw) as Record<string, unknown> | null;
    if (typeof v !== "object" || v === null) return NOTHING_KEPT;
    return {
      filter: {
        ...EMPTY_RUN_FILTER,
        projects: strings(v.projects),
        pipelines: strings(v.pipelines),
        launchers: strings(v.launchers),
        sessions: sessionsShownOf(v.sessions),
      },
      attributes: attributes(v.attributes),
      projectAttributes: attributes(v.projectAttributes),
    };
  } catch {
    return NOTHING_KEPT;
  }
}

export function saveKeptRunFilter({ filter, attributes, projectAttributes }: KeptRunFilter): void {
  try {
    const { projects, pipelines, launchers, sessions } = filter;
    localStorage.setItem(
      KEY,
      JSON.stringify({ projects, pipelines, launchers, sessions, attributes, projectAttributes }),
    );
  } catch {
    // quota / disabled / private mode → in-memory only for this session
  }
}
