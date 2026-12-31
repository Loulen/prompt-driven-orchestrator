/** PROTOTYPE CORE-771 (throwaway): « Archive N completed runs » on a Project's header. */
import { Archive, LoaderCircle } from "lucide-react";
import { Tooltip } from "../shared/ui/kit";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { RunTreeNode } from "../run/model/runTree";
import { useArchivingStore } from "../run/store/runsList/archivingRuns";
import { archive, projectSet, useBatch } from "./archive";
import { useFake } from "./fakeDaemon";
import { useCountShown } from "./mode";

export default function ProjectArchive({ groupKey, nodes, matches }: { groupKey: string; nodes: RunTreeNode[]; matches: (r: RunListEntry) => boolean }) {
  const runs = useFake((s) => s.runs);
  useArchivingStore((s) => s.ids);
  const withCount = useCountShown();
  const batch = useBatch(`project:${groupKey}`);
  if (batch)
    return (
      <Tooltip label={`Archiving ${batch.done} of ${batch.total} runs`}>
        <button type="button" className="d-btn d-btn--ghost d-btn--sm lp-count-btn" aria-busy data-testid="run-group-archive" onClick={(e) => e.stopPropagation()}>
          <LoaderCircle size={12} strokeWidth={1.5} className="d-spin" aria-hidden />
          <span className="lp-num">{batch.done}/{batch.total}</span>
        </button>
      </Tooltip>
    );
  const set = projectSet(runs, nodes, matches);
  if (set.total === 0) return null;
  const label = `Archive ${set.total} completed run${set.total === 1 ? "" : "s"}`;
  return (
    <Tooltip label={label} description={set.failedChildren > 0 ? `Includes ${set.failedChildren} failed child run${set.failedChildren === 1 ? "" : "s"}` : undefined}>
      <button
        type="button"
        className={`lp-hover-in ${withCount ? "d-btn d-btn--ghost d-btn--sm lp-count-btn" : "d-icon d-icon--sm"}`}
        aria-label={label}
        data-testid="run-group-archive"
        onKeyDown={(e) => e.stopPropagation()}
        onClick={(e) => {
          e.stopPropagation();
          void archive(runs, set.roots, `project:${groupKey}`);
        }}
      >
        <Archive size={12} strokeWidth={1.5} aria-hidden />
        {withCount && <span className="lp-num">{set.total}</span>}
      </button>
    </Tooltip>
  );
}
