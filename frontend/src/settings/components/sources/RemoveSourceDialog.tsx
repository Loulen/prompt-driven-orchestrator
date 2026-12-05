import { ConfirmDialog } from "../../../shared/ui/kit";
import { removeSource } from "../../../marketplace/api/sources";

/** Removing a Source: the extensions installed from it keep running, without updates. */
export default function RemoveSourceDialog({
  repo,
  installed,
  onClose,
  onRemoved,
}: {
  repo: string;
  /** How many installed extensions came from it. */
  installed: number;
  onClose: () => void;
  onRemoved: () => void;
}) {
  return (
    <ConfirmDialog
      title="Remove this Source?"
      target={repo}
      actionLabel="Remove"
      danger
      onClose={onClose}
      onConfirm={() => removeSource(repo).then(onRemoved)}
    >
      <p className="d-confirm__line">
        {installed === 0
          ? "No installed extension came from it."
          : `${installed} installed extension${installed > 1 ? "s" : ""} will keep running, without updates.`}
      </p>
    </ConfirmDialog>
  );
}
