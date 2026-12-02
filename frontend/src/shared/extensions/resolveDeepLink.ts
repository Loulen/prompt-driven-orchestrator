import { elementsAt } from "./catalogue";
import { STATS_TAB_LOCATION, type DeepLink, type OpenPage, type StatsTabLink } from "./deepLink";
import type { LoadedExtension } from "./store";

/**
 * The page `link` opens, or why it cannot: the extension is absent, its
 * interface is not loaded, or it has no page at that location. A deep link
 * opens the extension's first **page** there, in declaration order, whatever
 * its `when` (an address does not depend on the selection); the panels and
 * actions declared there are not addressable.
 */
export function resolveDeepLink(
  link: DeepLink,
  extensions: LoadedExtension[],
): { page: OpenPage } | { error: string } {
  const reached = reachable(link.extension, extensions);
  if ("error" in reached) return reached;
  const { name } = reached;
  const page =
    link.location &&
    elementsAt(extensions, link.location).find(
      (e) => e.extension.id === link.extension && e.contribution.type === "page",
    );
  if (!link.location || !page) {
    return { error: `The extension ${name} has no page for this link: it can't be opened.` };
  }
  return {
    page: { key: page.key, extension: link.extension, location: link.location, path: link.path },
  };
}

/** The name of the extension a link names, or why none of its elements opens: absent, or its interface not loaded. */
function reachable(extensionId: string, extensions: LoadedExtension[]): { name: string } | { error: string } {
  const extension = extensions.find((e) => e.entry.id === extensionId);
  if (!extension) {
    return { error: `Extension “${extensionId}” is not installed: this link can't be opened.` };
  }
  if (extension.status !== "ready") {
    return {
      error: `The interface of the extension ${extension.entry.name} is not loaded: this link can't be opened.`,
    };
  }
  return { name: extension.entry.name };
}

/**
 * The Stats tab `link` opens (its key on the Stats rail, `<extension>:<id>`),
 * or why it cannot: the extension is absent, its interface is not loaded, or
 * it contributes no tab to `stats/tab`. Like a page's link, it names the
 * extension's **first** tab there, whatever its `when`.
 */
export function resolveStatsTabLink(
  link: StatsTabLink,
  extensions: LoadedExtension[],
): { tab: { key: string; path: string } } | { error: string } {
  const reached = reachable(link.extension, extensions);
  if ("error" in reached) return reached;
  const tab = elementsAt(extensions, STATS_TAB_LOCATION).find(
    (e) => e.extension.id === link.extension && e.contribution.type === "tab",
  );
  if (!tab) {
    return { error: `The extension ${reached.name} has no Stats tab for this link: it can't be opened.` };
  }
  return { tab: { key: tab.key, path: link.path } };
}
