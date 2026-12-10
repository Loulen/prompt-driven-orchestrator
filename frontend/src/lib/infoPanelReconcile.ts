export interface InfoPanelReconcileInputs {
  /** The active edit-tab id captured at the previous render (the tracker snapshot). */
  prevTabId: string | null;
  /** The active edit-tab id now. */
  nextTabId: string | null;
  /** Whether the Pipeline Info peek overlay is currently open. */
  infoOpen: boolean;
  /** The store's last tab rekey (#774), if any: a rename moved a tab to a new id. */
  rekey?: { from: string; to: string } | null;
}

/**
 * Decide whether the Pipeline Info peek overlay should auto-close because the
 * active edit tab changed (#385).
 *
 * The overlay is toggled from the canvas and given TOP precedence by
 * `rightPaneOwner`, so while open it shadows whatever inspector the right pane
 * would otherwise show. Its content is bound to the ACTIVE tab (that tab's
 * pipeline / run), so when the active tab changes the overlay is describing a
 * tab that is no longer in focus — closing it is the coherent choice.
 *
 * Selecting a different run/library-pipeline/trigger-pipeline, and switching
 * tabs, all move `activeTabId` (run tabs are keyed `__run__<runId>`, so two
 * runs of the SAME pipeline still differ). Reselecting the already-active tab
 * leaves `activeTabId` unchanged (`prevTabId === nextTabId`) → keep it open.
 *
 * A REKEY is not a tab change (#948): a Save that renames the pipeline moves
 * the SAME tab to a new id (`prev → next` matches `rekey`) — the overlay still
 * describes the tab in focus, so it stays open.
 *
 * Keyed on the tab id, NOT on `selection`: the live-run auto-snap effect mutates
 * `selection` (none → node) with no user intent, which would spuriously close.
 */
export function shouldCloseInfoOnTabChange(input: InfoPanelReconcileInputs): boolean {
  if (!input.infoOpen || input.prevTabId === input.nextTabId) return false;
  // ADR-0088: a pipeline and its versions shown read only share one history:
  // « View » from the Versions tab keeps the panel on it.
  if (input.prevTabId && input.nextTabId && historyOf(input.prevTabId) === historyOf(input.nextTabId)) {
    return false;
  }
  const rekey = input.rekey;
  return !(rekey && rekey.from === input.prevTabId && rekey.to === input.nextTabId);
}

/** The pipeline whose history a tab shows: a version tab's pipeline, else the tab. */
function historyOf(tabId: string): string {
  const VERSION = "__version__";
  if (!tabId.startsWith(VERSION)) return tabId;
  const at = tabId.lastIndexOf("@");
  return at > VERSION.length ? tabId.slice(VERSION.length, at) : tabId;
}

/** A tab of the Pipeline info panel. */
export type TabId = "info" | "diff" | "repositories" | "manager" | "yaml" | "versions";

/** What the panel's context offers: a live Run (Diff / Repositories / Manager)
 *  or a pipeline with its history. */
export interface InfoTabContext {
  hasRun: boolean;
  /** ADR-0088: a registry pipeline's tab (or a version of it) has a history. */
  hasVersions?: boolean;
  /** CORE-383: the Run has no repository, hence no Diff tab. */
  noDiff?: boolean;
}

/**
 * The tab the panel actually SHOWS for a requested tab: a tab the context does
 * not offer (Diff / Repositories / Manager without a Run, Versions without a
 * history) falls back to Info.
 */
export function resolveInfoTab(tab: TabId, ctx: InfoTabContext): TabId {
  if ((tab === "manager" || tab === "diff" || tab === "repositories") && !ctx.hasRun) return "info";
  if (tab === "diff" && ctx.noDiff) return "info";
  if (tab === "versions" && !ctx.hasVersions) return "info";
  return tab;
}

/** The panel's open state and requested tab, as the app owns them (#938). */
export interface InfoPanelState {
  open: boolean;
  tab: TabId;
}

/** `(i)`: closes the panel when it is open, otherwise opens it on the Info tab. */
export function toggleInfoTab(state: InfoPanelState): InfoPanelState {
  if (state.open) return { ...state, open: false };
  return { open: true, tab: "info" };
}
