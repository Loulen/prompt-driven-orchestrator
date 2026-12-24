import type { SelectionKind } from "../pipeline/store/editState";

export type RightPaneOwner = "page" | "info" | "trigger" | "editTab" | "selectedNode";

export interface RightPaneInputs {
  /** A Trigger is selected in the left panel — its detail should own the pane. */
  triggerSelected: boolean;
  /** The pipeline/run info overlay is toggled open from the canvas. */
  infoPanelOpen: boolean;
  /** An edit tab (pipeline or run) owns the centre canvas. */
  hasEditTab: boolean;
  /** A mounted page's tab owns the centre (its guide, the pane). */
  pageOpen?: boolean;
  /** That page was mounted by a node of the Run shown, without a guide: the
   *  pane keeps that node's panel (CORE-628, `pageAuthorNode`). */
  pageKeepsNode?: boolean;
}

/**
 * Decide which view owns the right-hand detail pane.
 *
 * Precedence (highest first):
 *  0. `page`    — a mounted page's tab is shown in the centre: the pane is its
 *                 reading guide (or nothing, and it collapses). Not for a page
 *                 a node of the Run shown mounted without a guide: its node's
 *                 panel stays (CORE-628), through the owners below.
 *  1. `info`    — the explicit pipeline/run info overlay, toggled from the canvas.
 *  2. `trigger` — a Trigger is selected in the left panel. It wins over an open
 *                 edit tab: opening a run leaves a *persistent* edit tab behind
 *                 (`hasEditTab` stays true forever after, since the run tab never
 *                 closes on its own), so the previous `selectedTrigger && !hasEditTab`
 *                 guard made the Trigger detail — and its Fire history — permanently
 *                 unreachable once any run had been opened (#247). The canvas
 *                 reclaims the pane from a Trigger by clearing the Trigger
 *                 selection on the next canvas selection / tab switch, NOT through
 *                 this precedence (see the reconciliation effect in App).
 *  3. `editTab` — a node/edge/region selection or the Run panel for
 *                 the active edit tab.
 *  4. `selectedNode` — the legacy no-tab node detail path.
 *
 * The owners are mutually exclusive: callers render exactly one branch.
 */
export function rightPaneOwner(input: RightPaneInputs): RightPaneOwner {
  if (input.pageOpen && !input.pageKeepsNode) return "page";
  if (input.infoPanelOpen) return "info";
  if (input.triggerSelected) return "trigger";
  if (input.hasEditTab) return "editTab";
  return "selectedNode";
}

/** What of a mounted page says who mounted it and whether it has a guide. */
export interface PageAuthorship {
  run_id: string | null;
  node_id: string | null;
  guide: readonly unknown[] | null;
}

/**
 * The node whose panel stays in the right pane while `page` shows in the centre
 * (CORE-628): its author, when a node of the Run shown (`shownRunId`) mounted it
 * without a guide. `null` otherwise: a page with a guide keeps its guide, any
 * other page owns the pane as before.
 */
export function pageAuthorNode(page: PageAuthorship | null, shownRunId: string | null): string | null {
  if (!page || shownRunId == null || page.run_id !== shownRunId || !page.node_id) return null;
  return page.guide?.length ? null : page.node_id;
}

export interface RightPaneContentInputs {
  /** The view that owns the pane (`rightPaneOwner`). */
  owner: RightPaneOwner;
  /** The canvas selection kind (`editStore.selection.kind`). */
  selectionKind: SelectionKind;
  /** The active edit tab is a Run and its state is loaded — the Run panel shows. */
  runPanelShown: boolean;
  /**
   * The legacy no-tab path has something to render: a selected run node, a
   * Start/End node, or the "Run archived" notice.
   */
  legacyHasContent: boolean;
  /** The open page has a guide and the reader has not folded it into its rail. */
  guideShown?: boolean;
}

/**
 * Whether the right pane has nothing to show and collapses (Notion #6 / #949,
 * CONTEXT.md « Panneau de droite replié »).
 *
 * Mirrors App's render branches exactly: the pane collapses when the branch the
 * owner selects would paint nothing — a template tab with an empty selection
 * (its settings live in Pipeline info, opened by `i`), the home screen, closing
 * Pipeline info with nothing selected. It stays open for any canvas selection,
 * Pipeline info, a Trigger, the Run panel of a Run tab on an empty selection
 * (Q6), and the "Run archived" notice (Q7).
 */
export function rightPaneCollapsed(input: RightPaneContentInputs): boolean {
  switch (input.owner) {
    case "page":
      return !input.guideShown;
    case "info":
    case "trigger":
      return false;
    case "editTab":
      if (input.selectionKind === "none" || input.selectionKind === "run") {
        return !input.runPanelShown;
      }
      return false;
    case "selectedNode":
      return !input.legacyHasContent;
  }
}
