import { ConfirmDialog } from "../../../shared/ui/kit";
import { removeExtension } from "../../api/installedExtensions";

/**
 * Removing an installed extension: its screen, routes and CLI verbs go at once;
 * its data stays. One that answers authorization or identity says what its
 * removal changes, and the daemon is told it was confirmed.
 */
export default function RemoveExtensionDialog({
  extension,
  onClose,
  onRemoved,
}: {
  extension: { id: string; name: string; answers_rights?: boolean; data_dir?: string };
  onClose: () => void;
  onRemoved: () => void;
}) {
  return (
    <ConfirmDialog
      title={`Remove ${extension.name}?`}
      consequence="Its screen, routes and CLI verbs disappear at once."
      target={extension.data_dir ? `Data kept in ${extension.data_dir}` : undefined}
      actionLabel="Remove"
      danger
      onClose={onClose}
      onConfirm={() => removeExtension(extension.id, true).then(onRemoved)}
      data-testid="remove-extension-confirm"
    >
      {!extension.data_dir && <p className="d-confirm__line">Its data is kept.</p>}
      {extension.answers_rights && (
        <p className="d-confirm__line">
          It decides rights and identity: without it, those requests are decided by the other extensions only.
        </p>
      )}
    </ConfirmDialog>
  );
}
