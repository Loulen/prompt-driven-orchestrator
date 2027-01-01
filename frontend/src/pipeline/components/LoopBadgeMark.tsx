import type { ElementMarks } from "../../hooks/useElementMarks";
import { useEditStore } from "../store/editStore";
import type { LoopBadge } from "./EditNode";

/**
 * The `↻ 2/5` of a loop with one member, on that member's card. Such a loop has
 * no frame, so its badge opens its panel, as the frame's counter does.
 */
export function LoopBadgeMark({ badge, marks }: { badge: LoopBadge; marks: ElementMarks }) {
  const setSelection = useEditStore((s) => s.setSelection);
  const { regionId } = badge;
  const attributes = {
    "data-testid": badge.kind === "collection" ? "collection-badge" : "loop-badge",
    className: "cv-n__loop",
    "data-budget": badge.budgetReached || badge.waiting || undefined,
    title: [badge.kind === "collection" ? "Collection region" : "Loop region", badge.costTitle].filter(Boolean).join("\n"),
    ...marks,
  };
  const content = (
    <>
      {badge.text}
      {badge.costText != null && (
        <>
          {" · "}
          <span data-testid="loop-badge-cost" className="cv-n__loop-cost" data-warn={badge.costWarn || undefined}>
            {badge.costText}
          </span>
        </>
      )}
    </>
  );
  if (regionId === undefined) return <span {...attributes}>{content}</span>;
  return (
    <button
      type="button"
      {...attributes}
      onClick={(e) => {
        // Told to the canvas, whose click on a card would select the node instead.
        e.preventDefault();
        setSelection({ kind: "region", id: null, regionId });
      }}
    >
      {content}
    </button>
  );
}
