import type { BulkItemResult } from "../../../lib/bulk";
import { lossCounts, lossSummary, workNotRetainedOf } from "../../model/retainedWork";
import UnretainedWork from "../UnretainedWork";

/** What the refused archives of a bulk Cleanup would lose, and the way to archive them anyway. */
export default function RefusedArchives({ refused, nameOf }: { refused: BulkItemResult[]; nameOf: (runId: string) => string | undefined }) {
  const losses = refused.flatMap((item) => workNotRetainedOf(item.cause) ?? []);
  const summary = lossSummary(lossCounts(losses));
  const labels = new Map(refused.map((item) => [item.id, item.label]));
  return (
    <>
      <p className="m-0 text-text-3 text-xs" data-testid="bulk-refused-intro">
        {refused.length === 1 ? "This run holds" : "These runs hold"} work no other branch keeps
        {summary ? ` (${summary})` : ""}. Archive anyway archives {refused.length === 1 ? "it" : "them"} and deletes
        that work; Close leaves {refused.length === 1 ? "it" : "them"} selected.
      </p>
      <UnretainedWork
        losses={losses}
        roots={refused.map((item) => item.id)}
        nameOf={(id) => nameOf(id) ?? labels.get(id)}
        open="first"
      />
    </>
  );
}
