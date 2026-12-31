import type { Attributes } from "../../shared/extensions/attributes";
import { rangeBounds } from "./runDateFilter";
import { SESSIONS_HIDDEN } from "./listedSessions";
import type { RunFilterValue } from "./runFilter";

/**
 * CORE-377 — the query string of `GET /runs` for the section Archived
 * (CONTEXT.md « Archivés à la demande »): the archived Runs alone, the Filtre
 * de la liste and the Recherche de Runs applied by the daemon on the same keys
 * as `runFilter.ts`, then the page. The Date goes as the instants of the
 * browser's days (`date_from`, `date_to`), which the daemon cannot place.
 */

/** How many archived Runs a page holds. */
export const ARCHIVED_PAGE_SIZE = 50;

export interface ArchivedQuery {
  filter: RunFilterValue;
  /** The extensions' filters (`runs/filter`, `projects/filter`). */
  attributes: Attributes;
  projectAttributes: Attributes;
  search: string;
}

export function archivedQueryString(
  { filter, attributes, projectAttributes, search }: ArchivedQuery,
  page: { offset: number; limit: number },
  now: Date = new Date(),
): string {
  const params = new URLSearchParams({ archived: "only" });
  for (const v of filter.projects) params.append("project", v);
  for (const v of filter.pipelines) params.append("pipeline", v);
  for (const v of filter.launchers) params.append("launched_by", v);
  // Left out, the daemon leaves the sessions out too.
  if (filter.sessions !== SESSIONS_HIDDEN) params.set("sessions", filter.sessions);
  const bounds = filter.date.range ? rangeBounds(filter.date.range, now) : null;
  if (bounds) {
    params.set("date_mode", filter.date.mode);
    params.set("date_from", new Date(bounds.start).toISOString());
    params.set("date_to", new Date(bounds.end).toISOString());
  }
  for (const [k, v] of Object.entries(attributes)) if (v !== undefined) params.append(`attr.${k}`, v);
  for (const [k, v] of Object.entries(projectAttributes)) {
    if (v !== undefined) params.append(`project_attr.${k}`, v);
  }
  if (search.trim()) params.set("q", search.trim());
  params.set("offset", String(page.offset));
  params.set("limit", String(page.limit));
  return params.toString();
}
