import type { BulkRefusal } from "../../../pipeline/components/BulkActionModal";
import { workNotRetainedOf } from "../../model/retainedWork";
import RefusedArchives from "./RefusedArchives";

/**
 * The bulk Cleanup's refusal (CORE-584): a Run whose work is not retained is
 * refused (`409 work_not_retained`), told apart from a failure; the result
 * lists what each would lose and « Archive anyway » forces the archive of the
 * refused Runs only.
 */
export function archiveRefusal(
  nameOf: (runId: string) => string | undefined,
  force: (runId: string) => Promise<void>,
): BulkRefusal {
  return {
    isRefused: (cause) => workNotRetainedOf(cause) !== null,
    doneWord: "archived",
    render: (refused) => <RefusedArchives refused={refused} nameOf={nameOf} staySelected />,
    overrideLabel: "Archive anyway",
    overrideRunningLabel: "Archiving",
    override: force,
  };
}
