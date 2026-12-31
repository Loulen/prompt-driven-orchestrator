import type { BulkItemResult } from "../../../lib/bulk";
import BulkDialogFrame from "../../../pipeline/components/BulkDialogFrame";
import { Button } from "../../../shared/ui/kit";
import RefusedArchives from "./RefusedArchives";

interface Props {
  refused: BulkItemResult[];
  nameOf: (runId: string) => string | undefined;
  onClose: () => void;
  /** Archive them and lose their work; `byKeyboard`: the button was pressed with a key. */
  onArchiveAnyway: (byKeyboard: boolean) => void;
}

/**
 * The one dialog of an archive, for one Run or many (CORE-771): it opens on the
 * Runs the daemon refused and what each would lose, the focus on Cancel.
 * « Archive anyway » closes it; the rows wait in the list.
 */
export default function RefusedArchivesDialog({ refused, nameOf, onClose, onArchiveAnyway }: Props) {
  const one = refused.length === 1;
  return (
    <BulkDialogFrame
      title={one ? "Archive this run and lose its work?" : `Archive ${refused.length} runs and lose their work?`}
      phase="refused"
      size="m"
      alert
      onClose={onClose}
      actions={
        <>
          <Button size="sm" onClick={onClose} data-autofocus data-testid="refused-archives-cancel">
            Cancel
          </Button>
          <Button
            tone="danger"
            size="sm"
            onClick={(e) => {
              onClose();
              onArchiveAnyway(e.detail === 0);
            }}
            data-testid="refused-archives-force"
          >
            {one ? "Archive anyway" : `Archive anyway (${refused.length})`}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-2" data-testid="refused-archives">
        <RefusedArchives refused={refused} nameOf={nameOf} />
        <p className="m-0 text-text-3 text-xs" data-testid="refused-archives-remedy">
          To keep {one ? "it, merge or push its branch" : "them, merge or push their branches"} first, then archive.
        </p>
      </div>
    </BulkDialogFrame>
  );
}
