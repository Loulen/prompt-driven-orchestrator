import { useEffect } from "react";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";
import { useModalScreen } from "../../shared/lib/useForegroundSurface";

/**
 * ADR-0085: « Finish editing » with unsaved edits. Three ways out: keep
 * editing, save for this run then lock, or discard and lock. No Enter binding:
 * discarding is destructive and the user may have just been typing. Escape
 * keeps editing.
 */
export default function FinishEditingConfirmModal({
  onCancel,
  onDiscard,
  onSave,
}: {
  onCancel: () => void;
  onDiscard: () => void;
  onSave: () => void;
}) {
  // A modal made by hand: hides what is under it from the Agrandir shortcut.
  useModalScreen();
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") onCancel();
    }
    document.addEventListener("keydown", handleKey);
    return () => document.removeEventListener("keydown", handleKey);
  }, [onCancel]);

  const backdrop = useBackdropDismiss(onCancel);
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim"
      data-testid="finish-editing-backdrop"
      {...backdrop}
    >
      <div
        role="dialog"
        aria-label="Finish editing"
        data-testid="finish-editing-modal"
        className="flex w-[400px] max-w-[calc(90vw/var(--app-zoom,1))] flex-col rounded-lg border border-line bg-surface-1 p-4 shadow-lg text-sm"
        onClick={(e) => e.stopPropagation()}
      >
        <h3 className="font-medium text-text text-md">
          Finish editing with unsaved changes?
        </h3>
        <p className="mt-2 text-text-2">
          Your changes to this run are not saved. Finishing without saving throws them away; the run
          keeps its current pipeline.
        </p>
        <div className="mt-4 flex justify-end gap-2">
          <button
            onClick={onCancel}
            data-testid="finish-editing-cancel"
            className="cursor-pointer rounded-md border border-line-strong bg-surface-2 px-3 py-1.5 text-text-2 transition-colors hover:bg-hover text-xs"
          >
            Keep editing
          </button>
          <button
            onClick={onDiscard}
            data-testid="finish-editing-discard"
            className="cursor-pointer rounded-md border border-st-blocked/50 bg-surface-2 px-3 py-1.5 text-st-blocked transition-colors hover:bg-hover text-xs"
          >
            Discard changes
          </button>
          <button
            onClick={onSave}
            data-testid="finish-editing-save"
            className="cursor-pointer rounded-md bg-primary px-3 py-1.5 font-medium text-primary-ink transition-colors hover:bg-primary-hi text-xs"
          >
            Save for this run
          </button>
        </div>
      </div>
    </div>
  );
}
