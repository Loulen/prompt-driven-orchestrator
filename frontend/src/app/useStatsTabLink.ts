import { useEffect, useRef } from "react";
import { dismissTransientOverlays } from "../lib/overlays";
import { formatDeepLink, parseStatsTabLink, usePages } from "../shared/extensions/deepLink";
import { takeFollowedFrom } from "../shared/extensions/linkFollowed";
import { addressUnder } from "./selection";
import { resolveStatsTabLink } from "../shared/extensions/resolveDeepLink";
import { useExtensions, useExtensionsLoaded } from "../shared/extensions/store";
import type { StatsOpenIntent } from "../settings/components/SettingsSurface";
import { toast } from "../shared/ui/toast";
import { writeAddress } from "./useSelectionAddress";
import { listenToAddress } from "./addressListener";

/**
 * Follow the deep links toward an extension's Stats tab
 * (`#/ext/<extension>/stats/tab/<path>`), whoever wrote them: the
 * address bar on load, a markdown link, an extension's `CommandHost.open` or
 * its page setting `location.hash`. Once the extensions are loaded, Stats opens
 * on its defaults (period included), on the extension's first tab, which
 * receives `<path>` as `StatsTabContext.path`. A link Stats cannot honour (an
 * extension absent, not loaded, or without a tab) says so in the error toast
 * of the deep links and opens nothing. Either way the link leaves the address
 * bar in place for the address of the screen under Stats (the open page's
 * link, else the Sélection's, `currentAddress`, as the address it was followed
 * from said it: a node's link stays): Stats keeps nothing in the URL.
 */
export function useStatsTabLink(
  openStats: (intent: StatsOpenIntent) => void,
  currentAddress: () => string = () => "",
): void {
  const extensions = useExtensions();
  const loaded = useExtensionsLoaded();
  const openRef = useRef(openStats);
  const addressRef = useRef(currentAddress);
  useEffect(() => {
    openRef.current = openStats;
    addressRef.current = currentAddress;
  }, [openStats, currentAddress]);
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
      // Without a page, the Sélection's address (ADR « l'adresse suit la
      // Sélection »): Stats opens over it and keeps nothing in the URL.
      const open = usePages.getState().open;
      const back = open ? formatDeepLink(open.extension, open.location, open.path) : addressUnder(takeFollowedFrom(), addressRef.current());
      writeAddress(back, "replace");
      if ("error" in resolved) {
        toast(resolved.error, "error");
        return;
      }
      dismissTransientOverlays();
      openRef.current({ tab: "extension", key: resolved.tab.key, path: resolved.tab.path });
    };
    // A link on load waits for the extensions: this effect runs again once they are.
    follow();
    return listenToAddress(follow);
  }, [loaded]);
}

