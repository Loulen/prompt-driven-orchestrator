import { useState, type Dispatch, type SetStateAction } from "react";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import { nodeSessionEnded } from "../../model/nodeStatus";
import type { TerminalView } from "./types";

/**
 * How the terminal inset is laid out (#346). The fold is seeded at mount only:
 * its trigger is "clicking the node" (= selection / mount), not a live
 * transition. The panel is `key`-ed by Run and node, so selecting another
 * terminated node remounts → re-seeds → minimized; a node that settles under
 * the user's eyes is NOT folded reactively (that would be jarring — cf. #270
 * "agrandir = explicit gesture").
 *
 * The other way round, the folded bar says « ended »: it unfolds as soon as the
 * iteration on screen is no longer so, wherever the node was started again from
 * (CORE-684). A Retry from the panel unfolds it at once, by itself.
 */
export function useTerminalView(
  nodeStatus: NodeStatus,
  /** The status of the iteration on screen: an older one stays ended. */
  shownStatus: NodeStatus,
  isArchived?: boolean,
  initiallyExpanded?: boolean,
): [TerminalView, Dispatch<SetStateAction<TerminalView>>] {
  const [view, setView] = useState<TerminalView>(() => {
    if (initiallyExpanded) return "expanded"; // seam #270/#129 (dead in prod)
    return nodeSessionEnded(nodeStatus, isArchived) ? "minimized" : "split";
  });
  // Set while rendering, so the folded bar is never painted over a live session.
  if (view === "minimized" && !nodeSessionEnded(nodeStatus, isArchived) && !nodeSessionEnded(shownStatus, isArchived)) {
    setView("split");
  }
  return [view, setView];
}
