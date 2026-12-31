import type { BulkItemResult } from "../../../lib/bulk";
import { lossCounts, lossSummary, workNotRetainedOf } from "../../model/retainedWork";
import UnretainedWork from "../UnretainedWork";

interface Props {
  refused: BulkItemResult[];
  nameOf: (runId: string) => string | undefined;
  /** Closing leaves them ticked: said (the bulk Cleanup). */
  staySelected?: boolean;
}

/** What the refused archives would lose, and the way to archive them anyway. */
export default function RefusedArchives({ refused, nameOf, staySelected = false }: Props) {
  const one = refused.length === 1;
  // A parent and its child both selected and refused list the child twice: once each.
  const seen = new Set<string>();
  const losses = refused
    .flatMap((item) => workNotRetainedOf(item.cause) ?? [])
    .filter((loss) => !seen.has(loss.run_id) && Boolean(seen.add(loss.run_id)));
  const summary = lossSummary(lossCounts(losses));
  // One Run refused for its child runs' work alone: the sentence says whose it is.
  const childOnly = one && !losses.some((loss) => loss.run_id === refused[0].id);
  const holder = childOnly ? "A child run of this run holds" : one ? "This run holds" : "These runs hold";
  const labels = new Map(refused.map((item) => [item.id, item.label]));
  return (
    <>
      <p className="m-0 text-text-3 text-xs" data-testid="bulk-refused-intro">
        {holder} work no other branch keeps
        {summary ? ` (${summary})` : ""}. Archive anyway archives {one && !childOnly ? "it" : "them"} and deletes that work
        {staySelected ? `; Close leaves ${one ? "it" : "them"} selected.` : "."}
      </p>
      <UnretainedWork
        losses={losses}
        roots={refused.map((item) => item.id)}
        nameOf={(id) => nameOf(id) ?? labels.get(id)}
        open={one ? "all" : "first"}
      />
    </>
  );
}
