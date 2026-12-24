import { dismissTransientOverlays } from "../../lib/overlays";
import { usePages } from "../../shared/extensions/deepLink";
import type { ListedPageMount } from "../api/pages";
import { useMountedPages } from "./mountedPages";

/**
 * Show `mount` in its tab of the center panel, over any open extension page and any
 * transient overlay: what a deep link toward a page does, and the « Open in PDO » of the
 * pages a node mounted (CORE-628).
 */
export function openMountedPage(mount: ListedPageMount): void {
  usePages.setState({ open: null, requested: null });
  dismissTransientOverlays();
  useMountedPages.getState().openPage(mount);
}
