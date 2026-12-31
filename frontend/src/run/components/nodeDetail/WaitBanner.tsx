import type { ComponentProps } from "react";
import type { NodeState } from "../../../shared/generated/NodeState";
import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import { itemAskingElsewhere, nodeOnShow } from "../../model/nodeItem";
import AwaitingBanner from "./AwaitingBanner";

/**
 * #588 / ADR-0069: the wait of the iteration on screen. Only the iteration its
 * node speaks for, or an item of a collection, carries `awaiting`; an older
 * awaiting iteration (a reaped one) renders the bare shape. A *derived* wait (a
 * child awaiting) is a read-time overlay on the node rollup: that iteration is
 * trusted through `node.awaiting` as well, so the banner cannot vanish when the
 * two disagree.
 *
 * CORE-676: while another item of the collection asks, its question shows here
 * too, with the way to it.
 */
export default function WaitBanner({
  node,
  selectedIter,
  selectedIterStatus,
  completionReleased,
  nodeAwaitsOnLatestIter,
  onShowItem,
  pageAction,
  ...banner
}: {
  node: NodeState;
  selectedIter: number;
  selectedIterStatus: NodeStatus;
  completionReleased: boolean;
  nodeAwaitsOnLatestIter: boolean;
  /** Puts an item of the collection on screen. */
  onShowItem?: (iter: number) => void;
} & Omit<ComponentProps<typeof AwaitingBanner>, "awaiting" | "onShowItem">) {
  if (selectedIterStatus === "awaiting_user" || nodeAwaitsOnLatestIter) {
    if (completionReleased) return null;
    const shown = nodeOnShow(node, selectedIter);
    const current = shown.iter === selectedIter;
    return <AwaitingBanner {...banner} awaiting={current ? shown.awaiting : null} pageAction={current && pageAction} />;
  }
  const asking = itemAskingElsewhere(node, selectedIter);
  if (asking === null) return null;
  return (
    <AwaitingBanner
      awaiting={node.awaiting}
      terminalLive={banner.terminalLive}
      onShowItem={onShowItem && (() => onShowItem(asking))}
      elsewhere
    />
  );
}
