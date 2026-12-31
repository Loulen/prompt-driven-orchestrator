import type { BulkItemResult } from "../../../lib/bulk";
import { lossCounts, lossSummary, workNotRetainedOf } from "../../model/retainedWork";
import { useProposal } from "../../../proto771/mode";
import UnretainedWork from "../UnretainedWork";

/** What the refused archives of a bulk Cleanup would lose, and the way to archive them anyway. */
export default function RefusedArchives({ refused, nameOf }: { refused: BulkItemResult[]; nameOf: (runId: string) => string | undefined }) {
  // A parent and its child both selected and refused list the child twice: once each.
  const proposal = useProposal();
  const seen = new Set<string>();
  const losses = refused
    .flatMap((item) => workNotRetainedOf(item.cause) ?? [])
    .filter((loss) => !seen.has(loss.run_id) && Boolean(seen.add(loss.run_id)));
  const summary = lossSummary(lossCounts(losses));
  const labels = new Map(refused.map((item) => [item.id, item.label]));
  return (
    <>
      <p className="m-0 text-text-3 text-xs" data-testid="bulk-refused-intro">
        {refused.length === 1 ? "This run holds" : "These runs hold"} work no other branch keeps
        {summary ? ` (${summary})` : ""}. Archive anyway archives {refused.length === 1 ? "it" : "them"} and deletes
        that work{proposal ? "." : `; Close leaves ${refused.length === 1 ? "it" : "them"} selected.`}
      </p>
      <UnretainedWork
        losses={losses}
        roots={refused.map((item) => item.id)}
        nameOf={(id) => nameOf(id) ?? labels.get(id)}
        open="first"
      />
      {proposal && <p className="m-0 text-text-3 text-xs">To keep it, merge or push its branch first, then archive.</p>}
    </>
  );
}
