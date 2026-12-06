import { ConfirmDialog } from "../../shared/ui/kit";
import type { KeptData } from "../../shared/generated/KeptData";
import { purgeExtensionData } from "../../settings/api/installedExtensions";
import { sizeLabel } from "../model/listing";

/** Deleting the data folder a removed extension left: it names what goes, and cannot be undone. */
export default function PurgeDataDialog({
  id,
  name,
  kept,
  onClose,
  onPurged,
}: {
  id: string;
  name: string;
  kept: KeptData;
  onClose: () => void;
  onPurged: () => void;
}) {
  return (
    <ConfirmDialog
      title={`Delete ${name}'s data?`}
      consequence="This cannot be undone."
      target={`${sizeLabel(kept.bytes)} · ${kept.path}`}
      actionLabel="Delete"
      danger
      onClose={onClose}
      onConfirm={() => purgeExtensionData(id).then(onPurged)}
      data-testid="marketplace-purge-confirm"
    />
  );
}
