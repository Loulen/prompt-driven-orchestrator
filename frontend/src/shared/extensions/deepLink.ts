/**
 * The deep links of the extensions' pages (ADR-0081, amendment #29):
 * `#/ext/<extension>/<location>/<path>` opens the extension's page at
 * `<location>` (its first one there, in declaration order) and hands `<path>`
 * to its component. The open page and the address bar follow each other: an
 * opened page writes its link, a link typed, clicked or brought back by
 * « Back » opens its page.
 */

import { create } from "zustand";
import type { UiLocation } from "../generated/UiLocation";
import { requestLeave } from "./closeGuard";
import { noteFollowed } from "./linkFollowed";

/**
 * The locations whose elements are pages, hence reachable by deep link. A
 * page of `settings/page` shows in the Settings surface, on its rail entry;
 * the others full-window (`ExtensionPageHost`).
 */
export const PAGE_LOCATIONS = ["topbar/start", "topbar/end", "settings/page"] as const satisfies readonly UiLocation[];
export type PageLocation = (typeof PAGE_LOCATIONS)[number];

export const DEEP_LINK_PREFIX = "#/ext/";

/**
 * The core's own deep link toward a Run (CORE-1): `#/runs/<run_id>` closes the
 * open page, selects the Run in the list and shows its detail. The app shell
 * follows it (`useRunLink`); a Run the daemon does not know says so in a toast.
 * `#/runs/<run_id>/nodes/<node_id>` also selects the node and shows its
 * detail with its terminal (a node the Run does not hold opens the Run
 * alone), `…/nodes/<node_id>/iter/<n>` at its iteration `n`, and
 * `…/nodes/<node_id>/artifacts/<port>` lands on that node's I/O.
 */
export const RUN_LINK_PREFIX = "#/runs/";

/**
 * The core's deep link toward a Pipeline: `#/pipelines/<scope>/<id>` opens it
 * in its tab, the Sélection's address. The scope is part of the address: a
 * Pipeline of the library and one of a repo may share an id. The one-segment
 * `#/pipelines/<name>` names a Pipeline of the library by its id or its name,
 * as an extension writes it (CONTEXT.md « Lien profond vers un Pipeline »).
 */
export const PIPELINE_LINK_PREFIX = "#/pipelines/";

export interface DeepLink {
  extension: string;
  /** `null` when what follows the extension's id names no page location. */
  location: PageLocation | null;
  /** What follows the location; for an unknown location, everything after the id. */
  path: string;
}

/** Whether `href` is a deep link (`#/ext/…`, `/#/ext/…`). */
export function isDeepLink(href: string | null | undefined): href is string {
  return typeof href === "string" && (href.startsWith(DEEP_LINK_PREFIX) || href.startsWith(`/${DEEP_LINK_PREFIX}`));
}

/** Whether `href` is a deep link toward a Run (`#/runs/<id>`, `/#/runs/<id>`). */
export function isRunLink(href: string | null | undefined): href is string {
  return typeof href === "string" && (href.startsWith(RUN_LINK_PREFIX) || href.startsWith(`/${RUN_LINK_PREFIX}`));
}

/**
 * Whether `href` is a deep link toward a Pipeline (`#/pipelines/<scope>/<id>`,
 * `#/pipelines/<name>`, the same behind `/`).
 */
export function isPipelineLink(href: string | null | undefined): href is string {
  return (
    typeof href === "string" &&
    (href.startsWith(PIPELINE_LINK_PREFIX) || href.startsWith(`/${PIPELINE_LINK_PREFIX}`))
  );
}

/** Whether the interface follows `link` (`#/ext/…`, `#/runs/…`, `#/pipelines/…`): only then is it a link. */
export function isFollowable(link: string): boolean {
  return isDeepLink(link) || isRunLink(link) || isPipelineLink(link);
}

/**
 * The name of the Pipeline of the library `href` (or a hash, or a URL ending
 * with one) points at with `#/pipelines/<name>`, decoded; `null` if none. The
 * name is one segment: a `/` in it is encoded (`%2F`); a link of two segments
 * is the Sélection's (`parsePipelineLink`), not this one.
 */
export function parsePipelineNameLink(href: string): string | null {
  const at = href.indexOf(PIPELINE_LINK_PREFIX);
  if (at < 0) return null;
  const segment = href.slice(at + PIPELINE_LINK_PREFIX.length).replace(/\/+$/, "");
  if (!segment || segment.includes("/")) return null;
  try {
    return decodeURIComponent(segment);
  } catch {
    return null;
  }
}

/**
 * The deep link toward the Pipeline `name` of the library (`#/pipelines/<name>`,
 * one percent-encoded segment): it closes the open page and the surfaces,
 * opens the Pipeline's template and shows Pipeline info; the app shell
 * follows it (`usePipelineLink`) and, once found, writes the Pipeline's
 * Sélection address (`#/pipelines/<scope>/<id>`) in its place. A Pipeline the
 * library does not hold says so in a warning toast and changes nothing.
 */
export function formatPipelineNameLink(name: string): string {
  return `${PIPELINE_LINK_PREFIX}${encodeURIComponent(name)}`;
}

/** The Run, and the node in it (at an iteration), a Run link points at. */
export interface RunTarget {
  runId: string;
  nodeId: string | null;
  /** The node's iteration the link names; `null`: its current one. */
  iter: number | null;
}

/** The Run (and node) `href` (or a hash, or a URL ending with one) points at; `null` if none. */
export function parseRunTarget(href: string): RunTarget | null {
  const at = href.indexOf(RUN_LINK_PREFIX);
  if (at < 0) return null;
  let segments: string[];
  try {
    segments = href
      .slice(at + RUN_LINK_PREFIX.length)
      .replace(/\/+$/, "")
      .split("/")
      .map((segment) => decodeURIComponent(segment));
  } catch {
    return null;
  }
  if (segments.some((segment) => !segment || segment.includes("/"))) return null;
  const [runId, nodes, nodeId, what, value] = segments;
  if (segments.length === 1) return { runId, nodeId: null, iter: null };
  if (nodes !== "nodes") return null;
  if (segments.length === 3) return { runId, nodeId, iter: null };
  if (segments.length !== 5) return null;
  if (what === "artifacts") return { runId, nodeId, iter: null };
  if (what === "iter" && /^[1-9][0-9]*$/.test(value)) return { runId, nodeId, iter: Number(value) };
  return null;
}

/** The id of the Run `href` (or a hash, or a URL ending with one) points at; `null` if none. */
export function parseRunLink(href: string): string | null {
  return parseRunTarget(href)?.runId ?? null;
}

/** The deep link toward the Run `runId`. */
export function formatRunLink(runId: string): string {
  return `${RUN_LINK_PREFIX}${encodeURIComponent(runId)}`;
}

/**
 * The deep link toward the node `nodeId` of the Run `runId`, at its iteration
 * `iter` when given; the daemon writes it the same way (`node_link` of the
 * extension API).
 */
export function formatNodeLink(runId: string, nodeId: string, iter?: number | null): string {
  const node = `${formatRunLink(runId)}/nodes/${encodeURIComponent(nodeId)}`;
  return iter == null ? node : `${node}/iter/${iter}`;
}

/** The Pipeline a link points at: its scope and its id. */
export interface PipelineTarget {
  scope: string;
  id: string;
}

/** The Pipeline `href` (or a hash, or a URL ending with one) points at; `null` if none. */
export function parsePipelineLink(href: string): PipelineTarget | null {
  const at = href.indexOf(PIPELINE_LINK_PREFIX);
  if (at < 0) return null;
  let segments: string[];
  try {
    segments = href
      .slice(at + PIPELINE_LINK_PREFIX.length)
      .replace(/\/+$/, "")
      .split("/")
      .map((segment) => decodeURIComponent(segment));
  } catch {
    return null;
  }
  if (segments.length !== 2 || segments.some((segment) => !segment)) return null;
  const [scope, id] = segments;
  return { scope, id };
}

/** The deep link toward the Pipeline `id` of the scope `scope`. */
export function formatPipelineLink(scope: string, id: string): string {
  return `${PIPELINE_LINK_PREFIX}${encodeURIComponent(scope)}/${encodeURIComponent(id)}`;
}

/** The deep link `href` (or a hash, or a URL ending with one) stands for; `null` if none. */
export function parseDeepLink(href: string): DeepLink | null {
  const split = splitDeepLink(href);
  if (!split) return null;
  const { extension, after } = split;
  const location =
    PAGE_LOCATIONS.find((l) => after === l || after.startsWith(`${l}/`)) ?? null;
  const path = location ? after.slice(location.length + 1) : after;
  return { extension, location, path };
}

/**
 * The location of the Stats tabs (`stats/tab`): `#/ext/<extension>/stats/tab/<path>`
 * opens Stats on the extension's first tab and hands `<path>` to it as
 * `StatsTabContext.path`. Not a page: the app shell follows it
 * (`useStatsTabLink`), and the link then leaves the address bar.
 */
export const STATS_TAB_LOCATION = "stats/tab" satisfies UiLocation;

/** The extension's Stats tab, and the path handed to it, a deep link names. */
export interface StatsTabLink {
  extension: string;
  path: string;
}

/** The Stats tab `href` (or a hash, or a URL ending with one) points at; `null` if none. */
export function parseStatsTabLink(href: string): StatsTabLink | null {
  const split = splitDeepLink(href);
  if (!split) return null;
  const { extension, after } = split;
  if (after !== STATS_TAB_LOCATION && !after.startsWith(`${STATS_TAB_LOCATION}/`)) return null;
  return { extension, path: after.slice(STATS_TAB_LOCATION.length + 1).replace(/^\/+/, "") };
}

/** A deep link's extension id, and what follows it (decoded); `null` if `href` holds none. */
function splitDeepLink(href: string): { extension: string; after: string } | null {
  const at = href.indexOf(DEEP_LINK_PREFIX);
  if (at < 0) return null;
  const rest = decodeURI(href.slice(at + DEEP_LINK_PREFIX.length));
  const slash = rest.indexOf("/");
  const extension = slash < 0 ? rest : rest.slice(0, slash);
  if (!extension) return null;
  return { extension, after: slash < 0 ? "" : rest.slice(slash + 1) };
}

/** The deep link toward the Stats tab of `extension`, handing it `path`. */
export function formatStatsTabLink(extension: string, path = ""): string {
  return formatDeepLink(extension, STATS_TAB_LOCATION, path);
}

/** The deep link of `path` in the page of `extension` at `location` (or its Stats tab). */
export function formatDeepLink(
  extension: string,
  location: PageLocation | typeof STATS_TAB_LOCATION,
  path = "",
): string {
  const trimmed = path.replace(/^\/+/, "");
  return encodeURI(`${DEEP_LINK_PREFIX}${extension}/${location}${trimmed ? `/${trimmed}` : ""}`);
}

/** The page on screen. */
export interface OpenPage {
  /** Its contribution: `<extension id>:<contribution id>`. */
  key: string;
  extension: string;
  location: PageLocation;
  path: string;
}

interface PagesState {
  /** A deep link waiting for the extensions to load before it opens. */
  requested: DeepLink | null;
  open: OpenPage | null;
}

export const usePages = create<PagesState>(() => ({ requested: null, open: null }));

/** Point the address bar at `link`, or at no page; a new history entry. */
function writeAddress(link: string | null): void {
  const { pathname, search, hash } = window.location;
  const next = link ?? `${pathname}${search}`;
  if ((link ?? "") === hash) return;
  window.history.pushState(window.history.state, "", next);
}

/** Open the page `page`, and write its deep link. */
export function openPage(page: OpenPage): void {
  usePages.setState({ open: page, requested: null });
  writeAddress(formatDeepLink(page.extension, page.location, page.path));
}

/** Show another path of the open page. */
export function navigatePage(path: string): void {
  const open = usePages.getState().open;
  if (!open) return;
  openPage({ ...open, path: path.replace(/^\/+/, "") });
}

/** Close the page on screen, and leave its deep link. */
export function closePage(): void {
  usePages.setState({ open: null, requested: null });
  writeAddress(null);
}

/** Whether the page of `key` at `location` is the one on screen (`open`, the store's). */
export function isPageOpen(open: OpenPage | null, location: PageLocation, key: string): boolean {
  return open?.location === location && open.key === key;
}

/**
 * A page's entry in the top bar (CORE-183): opens its page, or closes it when it is on screen.
 * Either leaves the page of the top bar on screen, through its close guard (IIP-11).
 */
export function togglePage(page: OpenPage): void {
  requestLeave("topbar", () => {
    if (isPageOpen(usePages.getState().open, page.location, page.key)) closePage();
    else openPage(page);
  });
}

/** Close the open page if it is one of the Settings (`settings/page`), and leave its deep link. */
export function leaveSettingsPage(): void {
  if (usePages.getState().open?.location === "settings/page") closePage();
}

/** Forget any page and request (tests). */
export function resetPages(): void {
  usePages.setState({ open: null, requested: null });
}

/** Follow the address bar: the page its deep link names, or none. */
export function syncWithAddress(): void {
  // A link toward a Run is the app shell's (`useRunLink`): it closes the page
  // only once the Run is known.
  if (parseRunLink(window.location.hash)) return;
  // So is a link toward a Pipeline (`useSelectionLinks`, `usePipelineLink`).
  if (parsePipelineLink(window.location.hash) || parsePipelineNameLink(window.location.hash) !== null) return;
  // So is a link toward a Stats tab (`useStatsTabLink`): Stats opens over the page.
  if (parseStatsTabLink(window.location.hash)) return;
  const link = parseDeepLink(window.location.hash);
  const { open } = usePages.getState();
  if (!link) {
    if (open) usePages.setState({ open: null });
    return;
  }
  if (
    open &&
    open.extension === link.extension &&
    open.location === link.location &&
    open.path === link.path
  ) {
    return;
  }
  usePages.setState({ requested: link });
}

let hostsMounted = 0;

/** Count the mounted page hosts: a deep link followed without one reloads the app on it. */
export function registerPageHost(): () => void {
  hostsMounted += 1;
  return () => {
    hostsMounted -= 1;
  };
}

/**
 * Follow the deep link `href` (`#/ext/…`, `#/runs/<id>` or
 * `#/pipelines/<scope>/<id>` or `#/pipelines/<name>`): in the app, its page
 * opens, its Run or its Pipeline is selected, or the template of the Pipeline
 * of the library it names opens; elsewhere (the Review page), the app loads on
 * it.
 */
export function followDeepLink(href: string): void {
  const ext = href.indexOf(DEEP_LINK_PREFIX);
  const at =
    ext >= 0
      ? ext
      : parseRunLink(href)
        ? href.indexOf(RUN_LINK_PREFIX)
        : parsePipelineLink(href) || parsePipelineNameLink(href) !== null
          ? href.indexOf(PIPELINE_LINK_PREFIX)
          : -1;
  if (at < 0) return;
  const hash = href.slice(at);
  if (hostsMounted > 0) {
    // Before the move: the browser may tell the links about it at once.
    noteFollowed(hash);
    if (window.location.hash === hash) window.dispatchEvent(new HashChangeEvent("hashchange"));
    else window.location.hash = hash;
  } else {
    window.location.assign(`/${hash}`);
  }
}
