import { AlertTriangle, Archive, LoaderCircle, Pause, Play, RotateCcw, Trash2 } from "lucide-react";
import type { ArchiveIncomplete } from "../../../shared/generated/ArchiveIncomplete";
import { Tooltip } from "../../../shared/ui/kit";
import { RowAction } from "../../../shared/ui/leftList/HoverBar";
import { retryArchiveCleanup, useRetryingTeardown } from "../../store/runsList/retryingTeardowns";

/** Why each gesture of a row is refused, or `undefined` (CORE-205). */
export interface RowRefusals {
  cleanup?: string;
  pause?: string;
  resume?: string;
  retryAll?: string;
  forget?: string;
}

import { useProposal } from "../../../proto771/mode";
const Spinner = ((p: object) => <LoaderCircle {...p} className="d-spin" />) as unknown as typeof Archive;

interface Props {
  archiving?: boolean;
  whyNotArchive?: string;
  onArchive?: () => void;
  runId: string;
  /** An archived Run whose archive is incomplete (CORE-586). */
  incomplete?: ArchiveIncomplete;
  canPause: boolean;
  canResume: boolean;
  canRetryAll: boolean;
  canForget: boolean;
  refused: RowRefusals;
  onPause: () => void;
  onResume: () => void;
  onRetryAll: () => void;
  onForget: () => void;
}

/**
 * The one action of a row's hover bar its status calls for: Pause, Resume,
 * Retry all, « Retry archive cleanup » on an incomplete archive (the
 * archive's right), or Forget on another archived Run.
 */
export default function RunRowAction({
  runId, incomplete, canPause, canResume, canRetryAll, canForget, refused, onPause, onResume, onRetryAll, onForget,
  archiving, whyNotArchive, onArchive,
}: Props) {
  const proposal = useProposal();
  const retrying = useRetryingTeardown(runId);
  if (canPause) {
    return <RowAction icon={Pause} label="Pause" testId="pause-run-button" disabledReason={refused.pause} onClick={onPause} />;
  }
  if (canResume) {
    return <RowAction icon={Play} label="Resume" testId="resume-run-button" disabledReason={refused.resume} onClick={onResume} />;
  }
  if (canRetryAll && proposal) {
    return archiving ? (
      <RowAction icon={Spinner} label="Archiving…" testId="archive-run-button" disabledReason="It leaves the list once done" onClick={() => {}} />
    ) : (
      <RowAction icon={Archive} label="Archive" testId="archive-run-button" disabledReason={whyNotArchive} onClick={() => onArchive?.()} />
    );
  }
  if (canRetryAll) {
    return (
      <RowAction icon={RotateCcw} label="Retry all" testId="retry-all-button" disabledReason={refused.retryAll} onClick={onRetryAll} />
    );
  }
  if (incomplete) {
    return (
      <RowAction
        icon={RotateCcw}
        label="Retry archive cleanup"
        testId="retry-archive-cleanup-button"
        disabledReason={refused.cleanup ?? (retrying ? "Retrying…" : undefined)}
        // The request names its own failure (« Retrying archive cleanup »).
        onClick={() => void retryArchiveCleanup(runId, incomplete.bytes_left).catch(() => {})}
      />
    );
  }
  if (canForget) {
    return (
      <RowAction icon={Trash2} label="Forget" danger testId="forget-run-button" disabledReason={refused.forget} onClick={onForget} />
    );
  }
  return null;
}

/** The warning after the name of a Run whose archive is incomplete; its cause on hover. */
export function IncompleteMark({ incomplete }: { incomplete: ArchiveIncomplete }) {
  return (
    <Tooltip label={incomplete.cause}>
      <span className="lp-incomplete-mark" data-testid="run-archive-incomplete-mark" aria-label="Archive incomplete">
        <AlertTriangle size={12} strokeWidth={1.5} aria-hidden />
      </span>
    </Tooltip>
  );
}
