import { useEffect, useRef } from "react";
import { askCenterSoon } from "../pipeline/store/centerAsk";
import { fetchPageMounts } from "../platform/api/pages";
import { parsePageLink } from "../platform/model/mountedPage";
import { useActivePage, useMountedPages } from "../platform/store/mountedPages";
import { openMountedPage } from "../platform/store/openMountedPage";
import type { PageMount } from "../shared/generated/PageMount";
import { toast } from "../shared/ui/toast";
import { listenToAddress } from "./addressListener";
import { giveAddressBack } from "./useSelectionAddress";

/**
 * The mounted page in the app shell: the page tab shown in the center (another
 * pipeline or Run tab, or a Trigger, takes the center back), and whether its guide shows in the
 * right pane.
 */
export function useMountedPageShell(
  editActiveTabId: string | null,
  selectedTriggerId: string | null,
): {
  activePage: PageMount | null;
  guideShown: boolean;
} {
  const activePage = useActivePage();
  const guideOpen = useMountedPages((s) => s.guideOpen);
  const showPage = useMountedPages((s) => s.showPage);
  useEffect(() => showPage(null), [editActiveTabId, showPage]);
  // A Trigger selected in the list shows its detail, which a page's guide would hide.
  useEffect(() => {
    if (selectedTriggerId) showPage(null);
  }, [selectedTriggerId, showPage]);
  return { activePage, guideShown: guideOpen && (activePage?.guide?.length ?? 0) > 0 };
}

/**
 * Follow the deep links toward a mounted page (`#/pages/<name>`, what `pdo page mount`
 * prints for a page with a guide): the page opens in its tab of the center panel, its
 * guide in the right pane, over any open extension page. A name no mount has says so in
 * an error toast, and the link gives the address back to what is on screen
 * (`currentAddress`), as does a link given up for something else asked for before its
 * page was known. An opened page's link stays there: the address names the page shown
 * (`addressOf`), so a reload opens it again.
 */
export function usePageLink(currentAddress: () => string = () => ""): void {
  const addressRef = useRef(currentAddress);
  useEffect(() => {
    addressRef.current = currentAddress;
  }, [currentAddress]);
  useEffect(() => {
    let latest = 0;
    const follow = async () => {
      const name = parsePageLink(window.location.hash);
      if (!name) return;
      const attempt = ++latest;
      const stillAsked = askCenterSoon();
      let failure: string | null = null;
      let mount = null;
      try {
        mount = (await fetchPageMounts()).find((m) => m.name === name) ?? null;
        if (!mount) failure = `Page “${name}” is not mounted: this link can't be opened.`;
      } catch (cause) {
        failure = `Page “${name}” can't be opened: ${cause instanceof Error ? cause.message : String(cause)}`;
      }
      if (attempt !== latest || parsePageLink(window.location.hash) !== name) return;
      // Something else asked for meanwhile, still opening: the link is given up.
      if (!stillAsked()) return giveAddressBack(addressRef.current());
      if (mount) {
        openMountedPage(mount);
        return;
      }
      if (failure) toast(failure, "error");
      giveAddressBack(addressRef.current());
    };
    void follow();
    const stop = listenToAddress(follow);
    return () => {
      latest = -1;
      stop();
    };
  }, []);
}
