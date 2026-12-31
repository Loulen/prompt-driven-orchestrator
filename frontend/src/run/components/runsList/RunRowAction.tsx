import { AlertTriangle, Archive, Pause, Play, RotateCcw, Trash2 } from "lucide-react";
import type { ArchiveIncomplete } from "../../../shared/generated/ArchiveIncomplete";
import { Tooltip } from "../../../shared/ui/kit";
import { RowAction } from "../../../shared/ui/leftList/HoverBar";
import { retryArchiveCleanup, useRetryingTeardown } from "../../store/runsList/retryingTeardowns";

/** Why each gesture of a row is refused, or `undefined` (CORE-205). */
export interface RowRefusals {
  cleanup?: string;
  pause?: string;
  resume?: string;
  forget?: string;
}

interface Props {
  runId: string;
  /** An archived Run whose archive is incomplete (CORE-586). */
  incomplete?: ArchiveIncomplete;
  canPause: boolean;
  canResume: boolean;
  /** A finished Run, not archived yet. */
  canArchive: boolean;
  /** Its archive is under way: a spinner, inert. */
  archiving: boolean;
  /** Why it cannot be archived: a child Run still live, else the caller's right. */
  archiveRefused?: string;
  canForget: boolean;
  refused: RowRefusals;
  onPause: () => void;
  onResume: () => void;
  onArchive: (byKeyboard: boolean) => void;
  onForget: () => void;
}

/**
 * The one action of a row's hover bar its status calls for: Pause, Resume,
 * Archive on a finished Run, « Retry archive cleanup » on an incomplete archive (the
 * archive's right), or Forget on another archived Run.
 */
export default function RunRowAction({
  runId, incomplete, canPause, canResume, canArchive, archiving, archiveRefused, canForget, refused, onPause, onResume, onArchive, onForget,
}: Props) {
  const retrying = useRetryingTeardown(runId);
  if (archiving) {
    return <RowAction icon={Archive} label="Archiving…" testId="archive-run-button" busy onClick={() => {}} />;
  }
  if (canPause) {
    return <RowAction icon={Pause} label="Pause" testId="pause-run-button" disabledReason={refused.pause} onClick={onPause} />;
  }
  if (canResume) {
    return <RowAction icon={Play} label="Resume" testId="resume-run-button" disabledReason={refused.resume} onClick={onResume} />;
  }
  if (canArchive) {
    return (
      <RowAction
        icon={Archive}
        label="Archive"
        testId="archive-run-button"
        disabledReason={archiveRefused}
        // A click made with Enter or Space has no pointer: its detail is 0.
        onClick={(e) => onArchive(e.detail === 0)}
      />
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
