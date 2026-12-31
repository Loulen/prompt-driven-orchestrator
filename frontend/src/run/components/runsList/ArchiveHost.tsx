import { useEffect } from "react";
import { usePanelCollapse } from "../../../hooks/usePanelCollapse";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { archiveRoots } from "../../model/archiveRoots";
import { closeReview, useArchiveOutcome } from "../../store/runsList/archiveOutcome";
import { archiveRuns } from "../../store/runsList/archivingRuns";
import RefusedArchivesDialog from "./RefusedArchivesDialog";

/**
 * What an archive brings on screen at its end (CORE-771), mounted once over
 * the whole app: the person may have collapsed the Runs list or opened a
 * surface since the click. The dialog of the refused Runs, and the way back to
 * the list when « Show » asks for the section Archived (which
 * `useArchivedShown` opens).
 */
export default function ArchiveHost({ runs, closeSurfaces }: { runs: RunListEntry[]; closeSurfaces: (then: () => void) => void }) {
  const refused = useArchiveOutcome((s) => s.review);
  const shown = useArchiveOutcome((s) => s.show.asked);
  const { setCollapsed } = usePanelCollapse("runs");
  useEffect(() => {
    if (shown > 0) closeSurfaces(() => setCollapsed(false));
    // Once per « Show ».
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown]);
  if (!refused) return null;
  return (
    <RefusedArchivesDialog
      refused={refused}
      nameOf={(id) => runs.find((r) => r.run_id === id)?.name}
      onClose={closeReview}
      onArchiveAnyway={(byKeyboard) =>
        void archiveRuns(archiveRoots(runs, refused.map((item) => item.id)), { force: true, byKeyboard })
      }
    />
  );
}
