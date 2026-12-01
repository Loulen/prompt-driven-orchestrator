import { useEffect, useRef } from "react";
import { dismissTransientOverlays } from "../lib/overlays";
import { formatDeepLink, parseStatsTabLink, usePages } from "../shared/extensions/deepLink";
import { resolveStatsTabLink } from "../shared/extensions/resolveDeepLink";
import { useExtensions, useExtensionsLoaded } from "../shared/extensions/store";
import type { StatsOpenIntent } from "../settings/components/SettingsSurface";
import { toast } from "../shared/ui/toast";

/**
 * Follow the deep links toward an extension's Stats tab
 * (`#/ext/<extension>/stats/tab/<path>`, MT-10), whoever wrote them: the
 * address bar on load, a markdown link, an extension's `CommandHost.open` or
 * its page setting `location.hash`. Once the extensions are loaded, Stats opens
 * on its defaults (period included), on the extension's first tab, which
 * receives `<path>` as `StatsTabContext.path`. A link Stats cannot honour (an
 * extension absent, not loaded, or without a tab) says so in the error toast
 * of the deep links and opens nothing. Either way the link leaves the address
 * bar, as a Run's does: Stats keeps nothing in the URL.
 */
export function useStatsTabLink(openStats: (intent: StatsOpenIntent) => void): void {
  const extensions = useExtensions();
  const loaded = useExtensionsLoaded();
  const openRef = useRef(openStats);
  useEffect(() => {
    openRef.current = openStats;
  }, [openStats]);
  // Read by the address listener, which outlives the renders.
  const ready = useRef({ extensions, loaded });
  useEffect(() => {
    ready.current = { extensions, loaded };
  }, [extensions, loaded]);

  useEffect(() => {
    const follow = () => {
      const link = parseStatsTabLink(window.location.hash);
      if (!link || !ready.current.loaded) return;
      const resolved = resolveStatsTabLink(link, ready.current.extensions);
      // Back to the open page's link: Stats, once open, closes the page and clears
      // it; a refusal, or « Keep editing » in Settings' draft guard, keeps both.
      const open = usePages.getState().open;
      const { pathname, search } = window.location;
      const back = open ? formatDeepLink(open.extension, open.location, open.path) : `${pathname}${search}`;
      window.history.replaceState(window.history.state, "", back);
      if ("error" in resolved) {
        toast(resolved.error, "error");
        return;
      }
      dismissTransientOverlays();
      openRef.current({ tab: "extension", key: resolved.tab.key, path: resolved.tab.path });
    };
    // A link on load waits for the extensions: this effect runs again once they are.
    follow();
    window.addEventListener("hashchange", follow);
    window.addEventListener("popstate", follow);
    return () => {
      window.removeEventListener("hashchange", follow);
      window.removeEventListener("popstate", follow);
    };
  }, [loaded]);
}
