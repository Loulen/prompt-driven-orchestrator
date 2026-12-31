import { useCallback, useEffect, useRef } from "react";
import { useEditStore } from "../pipeline/store/editStore";
import { askCenterSoon } from "../pipeline/store/centerAsk";
import { useNodeLinkFocus } from "../run/store/nodeLinkFocus";
import { fetchRun } from "../run/api/runs";
import type { RunState } from "../shared/generated/RunState";
import { dismissTransientOverlays } from "../lib/overlays";
import { formatDeepLink, parseRunLink, parseRunTarget, usePages } from "../shared/extensions/deepLink";
import { ApiError } from "../shared/http/client";
import { toast } from "../shared/ui/toast";
import { writeAddress } from "./useSelectionAddress";
import { listenToAddress } from "./addressListener";

/**
 * Follow the deep links toward a Run (`#/runs/<run_id>`, CORE-1), whoever wrote
 * them: the address bar on load, a markdown link, an extension's
 * `CommandHost.open` or its page setting `location.hash`. A known Run closes the
 * open extension page, gives way to any transient overlay and is selected as a
 * click in the list would; an unknown one says so in an error toast and changes
 * nothing. A Run opened keeps its link in the address bar, which follows the
 * Sélection (ADR « l'adresse suit la Sélection »); an unknown one gives the
 * address back to what is on screen (`currentAddress`, or the extension page
 * still open). A link toward a node (`#/runs/<id>/nodes/<node>[/iter/<n>]`)
 * selects it, at that iteration, once its Run is shown, in place of its Nœud
 * d'atterrissage; a node the Run does not hold leaves the Run alone.
 */
export function useRunLink(
  onSelectRun: (runId: string, options?: { land?: boolean }) => void | Promise<void>,
  onSelectNode?: (nodeId: string, iter: number | null, runId: string) => void,
  currentAddress: () => string = () => "",
): void {
  const selectRef = useRef(onSelectRun);
  const nodeRef = useRef(onSelectNode);
  const addressRef = useRef(currentAddress);
  useEffect(() => {
    selectRef.current = onSelectRun;
    nodeRef.current = onSelectNode;
    addressRef.current = currentAddress;
  }, [onSelectRun, onSelectNode, currentAddress]);

  useEffect(() => {
    // Only the last link followed counts: a late answer for an earlier one is dropped.
    let latest = 0;
    const giveAddressBack = () => {
      const open = usePages.getState().open;
      const back = open ? formatDeepLink(open.extension, open.location, open.path) : addressRef.current();
      writeAddress(back, "replace");
    };
    const follow = async () => {
      const target = parseRunTarget(window.location.hash);
      if (!target) return;
      const { runId, nodeId, iter } = target;
      const attempt = ++latest;
      const stillAsked = askCenterSoon();
      let failure: string | null = null;
      let run: RunState | null = null;
      try {
        run = await fetchRun(runId);
      } catch (cause) {
        failure =
          cause instanceof ApiError && cause.status === 404
            ? `Run “${runId}” not found: this link can't be opened.`
            : `Run “${runId}” can't be opened: ${cause instanceof Error ? cause.message : String(cause)}`;
      }
      if (attempt !== latest || parseRunLink(window.location.hash) !== runId) return;
      // Something else asked for meanwhile, still opening: the link is given up.
      if (!stillAsked()) return giveAddressBack();
      if (failure === null) {
        usePages.setState({ open: null, requested: null });
        dismissTransientOverlays();
        const linkedNode = nodeId && run && runHoldsNode(run, nodeId) ? nodeId : null;
        const selected = selectRef.current(runId, { land: linkedNode == null });
        if (linkedNode) {
          void Promise.resolve(selected).then(() => nodeRef.current?.(linkedNode, iter, runId));
        }
        return;
      }
      toast(failure, "error");
      giveAddressBack();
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
 * The Run selection of a followed link that first leaves Settings or Stats
 * (through Settings' guard), as the palette does: a link clicked on one of
 * them (the disk banner's Runs, a markdown link) would otherwise open its Run
 * hidden behind it (CORE-396). Kept by the guard, the Run is not selected.
 */
export function useSelectLeavingSurfaces(
  closeSurfaces: (then?: () => void) => void,
  select: (runId: string, options?: { land?: boolean }) => void | Promise<void>,
): (runId: string, options?: { land?: boolean }) => Promise<void> {
  return useCallback(
    (runId: string, options?: { land?: boolean }) =>
      new Promise<void>((resolve) =>
        closeSurfaces(() => void Promise.resolve(select(runId, options)).then(() => resolve())),
      ),
    [closeSurfaces, select],
  );
}

/** Whether `run` holds the node `nodeId`: started, or defined by its pipeline. */
function runHoldsNode(run: RunState, nodeId: string): boolean {
  return nodeId in (run.nodes ?? {}) || (run.node_defs ?? []).some((def) => def.id === nodeId);
}

/**
 * What a link toward a node does once its Run is shown (CORE-203): select the
 * node on the canvas, so its detail and its terminal show, Pipeline info
 * giving way (`closeInfo`), and ask its panel for the iteration the link names.
 */
export function useLinkedNodeSelection(
  closeInfo: (open: false) => void,
): (nodeId: string, iter: number | null, runId: string) => void {
  const setSelection = useEditStore((s) => s.setSelection);
  const openNodeLink = useNodeLinkFocus((s) => s.open);
  return useCallback(
    (nodeId, iter, runId) => {
      // Another Run took the center while this one opened: the node is not of its tab.
      const { openTabs, activeTabId } = useEditStore.getState();
      if (openTabs.find((t) => t.id === activeTabId)?.runId !== runId) return;
      closeInfo(false);
      setSelection({ kind: "node", id: nodeId });
      openNodeLink(runId, nodeId, iter);
    },
    [closeInfo, setSelection, openNodeLink],
  );
}
