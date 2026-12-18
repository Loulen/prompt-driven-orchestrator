/**
 * The mounts de port as the app shows them (CONTEXT.md « Mount de port »): an app served
 * at its own origin `<name>.<Pages domain>`, entered through PDO by
 * `/pages/<name>/open`, framed by PDO only. Pure: no React, no fetch.
 */

import type { PageMount } from "../../shared/generated/PageMount";

/** The port of `mount` when it is a mount de port; `null` for a mount de répertoire. */
export function portOf(mount: PageMount): number | null {
  return "port" in mount ? mount.port : null;
}

/** The entry link of the mount de port `name` under `base` (`""` for this origin): PDO gives
 *  the ticket, then sends on to the app's origin, at `to` when given (a path of the app). */
export function portEntryUrl(base: string, name: string, to?: string): string {
  const url = `${base.replace(/\/+$/, "")}/pages/${name}/open`;
  return to ? `${url}?to=${encodeURIComponent(to)}` : url;
}

/** The browser window « Open in a new tab » opens the app in: one per mount, reused. */
export function portWindowName(name: string): string {
  return `pdo-page-${name}`;
}

/** `link` resolved against the app's root, as a path: `orders?id=3` -> `/orders?id=3`. */
function appPath(link: string): string {
  const url = new URL(link, "http://app.invalid/");
  return `${url.pathname}${url.search}${url.hash}`;
}

/**
 * The path of the app a guide entry's `link` leads to, from `from`, the path the guide last
 * led the frame to (the app's root at first): an anchor scrolls that page (`#notifs` after
 * `/demandes` -> `/demandes#notifs`); a path, relative or from the root, is the app's own.
 * The frame is cross-origin: where the person went by hand is not known.
 */
export function guidedAppPath(link: string, from = "/"): string {
  if (link.startsWith("#")) return `${from.split("#")[0]}${link}`;
  return appPath(link);
}

/**
 * Where the frame of the mount de port `name` goes to show `path`, a path of its app: the
 * app's own origin. Without the origin (an older daemon), the entry link with `to`.
 */
export function portFrameUrl(name: string, origin: string | undefined, path: string): string {
  if (!origin) return portEntryUrl("", name, path);
  return `${origin.replace(/\/+$/, "")}${path}`;
}

/**
 * The `sandbox` of a mount de port's frame: the app runs, keeps its own origin (its
 * cookie), posts forms, opens popups and dialogs, downloads; never `allow-top-navigation`,
 * so an app that breaks out of frames cannot replace PDO.
 */
export const PORT_FRAME_SANDBOX =
  "allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads";
