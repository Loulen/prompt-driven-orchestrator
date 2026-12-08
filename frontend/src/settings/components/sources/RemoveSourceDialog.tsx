import { ConfirmDialog } from "../../../shared/ui/kit";
import { removeSource } from "../../../marketplace/api/sources";
import { brandName } from "../../../shared/ui/brand/brand";

/**
 * Removing a Source: the extensions installed from it keep running, without
 * updates. A Source par défaut says first that it will not come back by itself.
 */
export default function RemoveSourceDialog({
  repo,
  byDefault = false,
  installed,
  onClose,
  onRemoved,
}: {
  repo: string;
  /** The instance listed it by default. */
  byDefault?: boolean;
  /** How many installed extensions came from it. */
  installed: number;
  onClose: () => void;
  onRemoved: () => void;
}) {
  return (
    <ConfirmDialog
      title={byDefault ? "Remove this default Source?" : "Remove this Source?"}
      target={repo}
      actionLabel="Remove"
      danger
      onClose={onClose}
      onConfirm={() => removeSource(repo).then(onRemoved)}
    >
      {byDefault && (
        <p className="d-confirm__line">
          {brandName()} lists it by default. Removed, it does not come back after a restart or an update; add it again by hand to get it back.
        </p>
      )}
      <p className="d-confirm__line">
        {installed === 0
          ? "No installed extension came from it."
          : `${installed} installed extension${installed > 1 ? "s" : ""} will keep running, without updates.`}
      </p>
    </ConfirmDialog>
  );
}
