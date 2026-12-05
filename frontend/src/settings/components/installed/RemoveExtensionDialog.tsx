import { ConfirmDialog } from "../../../shared/ui/kit";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { removeExtension } from "../../api/installedExtensions";

/** Removing an installed extension: its screen, routes and CLI verbs go at once; its data stays. */
export default function RemoveExtensionDialog({
  extension,
  onClose,
  onRemoved,
}: {
  extension: ExtensionView;
  onClose: () => void;
  onRemoved: () => void;
}) {
  return (
    <ConfirmDialog
      title={`Remove ${extension.name}?`}
      consequence="Its screen, routes and CLI verbs disappear at once."
      actionLabel="Remove"
      danger
      onClose={onClose}
      onConfirm={() => removeExtension(extension.id).then(onRemoved)}
    >
      <p className="d-confirm__line">Its data is kept.</p>
    </ConfirmDialog>
  );
}
