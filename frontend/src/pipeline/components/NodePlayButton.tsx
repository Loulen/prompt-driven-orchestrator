import { useInternalNode, ViewportPortal } from "@xyflow/react";
import { Play } from "lucide-react";
import { Tooltip } from "../../shared/ui/kit";
import { NODE_PLAY_Z } from "./editEdgeDerivation";

interface NodePlayButtonProps {
  nodeId: string;
  /** The node's name, for the button's own. */
  label: string;
  kind: "start" | "retry";
  /** CORE-205: why the caller may not press it (greyed, its tooltip says why). */
  refused?: string;
  onPlay: () => void;
}

/**
 * ADR-0086: the ▶ on a card's top right corner — start an on-demand node, or run
 * a skipped branch as if it had been taken.
 *
 * Drawn in the viewport, not in the node: edges draw above the cards (#845), and
 * a node's wrapper is a stacking context, so a button inside it can never come
 * before the hit area of an edge that passes by the corner and takes its click.
 * `nopan` keeps a press on it from moving the canvas.
 */
export default function NodePlayButton({ nodeId, label, kind, refused, onPlay }: NodePlayButtonProps) {
  const node = useInternalNode(nodeId);
  // As its card: nothing to place until xyflow has measured it.
  if (node?.measured.width == null) return null;
  const { x, y } = node.internals.positionAbsolute;
  return (
    <ViewportPortal>
      <div
        className="cv-n__playat"
        style={{ transform: `translate(${x + node.measured.width}px, ${y}px)`, zIndex: NODE_PLAY_Z }}
      >
        <Tooltip label={kind === "start" ? "Start" : "Run as if taken"} description={refused}>
          <button
            type="button"
            data-testid="node-play-btn"
            data-play={kind}
            aria-label={kind === "start" ? `Start ${label}` : `Run ${label} again`}
            aria-disabled={refused ? true : undefined}
            onClick={(e) => {
              e.stopPropagation();
              if (!refused) onPlay();
            }}
            className="nodrag nopan cv-n__play"
          >
            <Play size={10} strokeWidth={1.75} aria-hidden />
          </button>
        </Tooltip>
      </div>
    </ViewportPortal>
  );
}
