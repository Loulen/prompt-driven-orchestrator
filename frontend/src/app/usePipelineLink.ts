import { useEffect, useRef } from "react";
import { fetchPipelines } from "../pipeline/api/pipelines";
import { useEditStore } from "../pipeline/store/editStore";
import { askCenterSoon } from "../pipeline/store/centerAsk";
import { requestInfoTab } from "../pipeline/store/infoRequest";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import { findPipeline } from "../shared/extensions/pipelineKnown";
import { dismissTransientOverlays } from "../lib/overlays";
import { formatDeepLink, formatPipelineLink, parsePipelineNameLink, usePages } from "../shared/extensions/deepLink";
import { writeAddress } from "./useSelectionAddress";
import { addressShows, addressUnder } from "./selection";
import { takeFollowedFrom } from "../shared/extensions/linkFollowed";
import { restorePipelineReturn, showPendingScreen, usePipelineLinkReturn } from "../shared/extensions/pipelineLinkReturn";
import { showToast } from "../shared/ui/toast";
import { arrivedFrom, listenToAddress } from "./addressListener";

/**
 * Follow the deep links toward a Pipeline of the library by its name
 * (`#/pipelines/<name>`, one segment; `#/pipelines/<scope>/<id>` is the
 * Sélection's, `useSelectionLinks`),
 * whoever wrote them: the address bar, a markdown link, an extension's
 * `pipelineLink` in an `<a href>`, `CommandHost.open` or `location.hash`. A
 * Pipeline the library holds (by id, else by name) closes the surfaces and the
 * open page (`closeSurfaces`, Settings through its guard), gives way to any
 * transient overlay, opens its template and shows Pipeline info; followed from
 * the app, the editor then offers « Back to <screen> ». An unknown one says so
 * in a warning toast and changes nothing. Either way the link leaves the
 * address bar in place: the Pipeline's Sélection address
 * (`#/pipelines/<scope>/<id>`) takes its place, else the address of the
 * screen that stays (`currentAddress`), so « Back » returns to the screen it
 * was followed from.
 */
export function usePipelineLink(
  closeSurfaces: (then?: () => void) => void,
  currentAddress: () => string = () => "",
): void {
  const closeRef = useRef(closeSurfaces);
  const addressRef = useRef(currentAddress);
  useEffect(() => {
    closeRef.current = closeSurfaces;
    addressRef.current = currentAddress;
  }, [closeSurfaces, currentAddress]);

  useEffect(() => {
    // Only the last link followed counts: a late answer for an earlier one is dropped.
    let latest = 0;
    // A link on load has no screen of the app behind it: no way back.
    let loaded = false;
    const follow = async () => {
      const fromApp = loaded;
      loaded = true;
      const name = parsePipelineNameLink(window.location.hash);
      if (name === null) {
        // « Back » (or any other link) left the Pipeline: its way back is
        // gone, the screen it was followed from shows again.
        if (fromApp) restorePipelineReturn(arrivedFrom);
        return;
      }
      const attempt = ++latest;
      const stillAsked = askCenterSoon();
      const screen = usePipelineLinkReturn.getState().screen;
      const from = useEditStore.getState().activeTabId;
      // The entry the link was followed from: « Back » shows its screen again there only.
      const followedFrom = takeFollowedFrom();
      const at = followedFrom ?? addressRef.current();
      // Not followed by the app: the browser tells where it came from, once it announces the move.
      const followedLink = followedFrom === null ? window.location.hash : undefined;
      let found: PipelineListEntry | null = null;
      let failure: { title: string; message: string } | null = null;
      try {
        found = findPipeline(await fetchPipelines(), name);
        if (!found) failure = { title: "Pipeline not found", message: `“${name}” no longer exists: it was renamed or deleted.` };
      } catch (cause) {
        const why = cause instanceof Error ? cause.message : String(cause);
        failure = { title: "Pipeline can't be opened", message: `“${name}”: ${why}` };
      }
      if (attempt !== latest || parsePipelineNameLink(window.location.hash) !== name) return;
      const open = usePages.getState().open;
      // The link leaves the address bar in place, no entry of its own: found,
      // the Pipeline's Sélection address takes its place (the Sélection then
      // says it, ADR « l'adresse suit la Sélection »), so « Back » returns to
      // the entry it was followed from; unknown, the screen that stays (its
      // page's link, else its Sélection's address).
      const stays = open ? formatDeepLink(open.extension, open.location, open.path) : addressUnder(followedFrom, addressRef.current());
      // Something else asked for meanwhile, still opening: the link is given up.
      const givenUp = !stillAsked();
      const address = found && failure === null && !givenUp ? formatPipelineLink(found.scope, found.id) : stays;
      // Before closing the page: its close then finds no link to leave.
      writeAddress(address, "replace");
      if (givenUp) return;
      if (failure !== null || !found) {
        showToast({ kind: "warning", ...(failure ?? { title: "Pipeline not found", message: `“${name}”` }) });
        return;
      }
      const pipeline = found;
      usePages.setState({ open: null, requested: null });
      dismissTransientOverlays();
      closeRef.current(() => {
        void useEditStore
          .getState()
          .openPipeline(pipeline.id, pipeline.scope)
          .then(() => {
            // Given up for something else opened meanwhile (CORE-706): nothing to show of it.
            const { activeTabId, pendingSingleTab } = useEditStore.getState();
            if (activeTabId !== pipeline.id && pendingSingleTab?.tab?.id !== pipeline.id) return;
            requestInfoTab("info");
            usePipelineLinkReturn.setState({
              back: fromApp ? { tabId: pipeline.id, label: screen?.label ?? null, link: screen?.link ?? null, from, at, followedLink } : null,
            });
          });
      });
    };
    void follow();
    const stop = listenToAddress(follow);
    return () => {
      latest = -1;
      stop();
    };
  }, []);
}

/**
 * Show again the screen « Back » left a Pipeline for (Stats on an extension's
 * tab, `restorePipelineReturn`), once the entry reached shows its Sélection
 * `address`: selected first, the screen then opens over it.
 */
export function usePendingScreen(address: string): void {
  const pending = usePipelineLinkReturn((s) => s.pending);
  useEffect(() => {
    if (pending) showPendingScreen(address, addressShows);
  }, [pending, address]);
}
