import { portEntryUrl, portWindowName } from "../model/portMount";

/** The browser tabs « Open in a new tab » opened, by mount name, while PDO stays loaded. */
const opened = new Map<string, Window>();

/**
 * Opens the app of the mount de port `name` alone, in a browser tab of its own, reused
 * (CORE-595). The tab loses its opener before it leaves PDO's origin: the app cannot replace
 * PDO's tab (`window.opener.location`). A browser no longer finds such a tab by its name, so
 * PDO keeps it and brings it back to the front at the next click (the app stays where it
 * is). `false` when the browser blocked the tab: the link then opens on its own, `noopener`.
 */
export function openAppAlone(name: string): boolean {
  const known = opened.get(name);
  if (known && !known.closed) {
    known.focus();
    return true;
  }
  const tab = window.open("", portWindowName(name));
  if (!tab) return false;
  try {
    tab.opener = null;
    tab.location.href = portEntryUrl("", name);
  } catch {
    // A tab of that name the app's origin already holds (PDO loaded again): leave it to the link.
    return false;
  }
  opened.set(name, tab);
  return true;
}
