/**
 * The words of the Capacité gauge (CONTEXT.md « Jauge de capacité »): what a
 * Runner's line counts, whether the instance is full, and where a click goes.
 */

import type { RunnerCapacity } from "../../shared/generated/RunnerCapacity";
import type { RunnerCapacityLine } from "../../shared/generated/RunnerCapacityLine";
import { parseDeepLink } from "../../shared/extensions/deepLink";
import type { LoadedExtension } from "../../shared/extensions/store";

/** No place: a Runner that takes no Run. */
const NO_PLACE = "—";

/**
 * Full once every place is taken, past it included (a Runner draining): a new
 * Run would wait. Unlike the sessions gauge, never a place before.
 */
export function isFull(capacity: RunnerCapacity): boolean {
  return capacity.busy >= capacity.places;
}

/** A Runner's Runs on its places: `2/10`, `1/—` without places, `—` with neither. */
export function lineCount(line: RunnerCapacityLine): string {
  if (line.places == null) return line.busy > 0 ? `${line.busy}/${NO_PLACE}` : NO_PLACE;
  return `${line.busy}/${line.places}`;
}

/** Where the gauge's link goes, as people name it. */
export type Destination =
  | { kind: "settings"; page: string }
  | { kind: "page"; page: string }
  | { kind: "link" };

/**
 * The destination of `link`: a page of an extension it deep-links to (in the
 * Settings, or full-window), named by its label; any other link, unnamed.
 */
export function destinationOf(link: string, extensions: LoadedExtension[]): Destination {
  const deep = parseDeepLink(link);
  if (!deep?.location) return { kind: "link" };
  const page = extensions
    .find((e) => e.entry.id === deep.extension)
    ?.entry.ui?.contributions.find((c) => c.location === deep.location);
  if (!page) return { kind: "link" };
  return deep.location === "settings/page" ? { kind: "settings", page: page.label } : { kind: "page", page: page.label };
}
