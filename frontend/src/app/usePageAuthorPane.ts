import { useEffect } from "react";
import { pageAuthorNode } from "../lib/rightPaneOwner";
import { useEditStore } from "../pipeline/store/editStore";
import type { OpenPipeline } from "../pipeline/store/editState";
import type { PageMount } from "../shared/generated/PageMount";
import type { RunState } from "../shared/generated/RunState";

/**
 * A page a node of the Run shown mounted, without a guide, opens in the centre beside
 * that node's panel (CORE-628): the right pane keeps the node, selected on the canvas
 * underneath when the page opens, so its terminal stays at hand. Returns whether the
 * page shown is such a page; a page with a guide keeps its guide.
 */
export function usePageAuthorPane(
  activePage: PageMount | null,
  editTab: OpenPipeline | undefined,
  selectedRun: RunState | null,
): boolean {
  const shownRunId =
    editTab?.scope === "run" && editTab.runId != null && editTab.runId === selectedRun?.run_id ? editTab.runId : null;
  const author = pageAuthorNode(activePage, shownRunId);
  const pageName = activePage?.name ?? null;
  useEffect(() => {
    if (author == null) return;
    const { selection, setSelection } = useEditStore.getState();
    if (selection.kind !== "node" || selection.id !== author) setSelection({ kind: "node", id: author });
  }, [author, pageName]);
  return author != null;
}
