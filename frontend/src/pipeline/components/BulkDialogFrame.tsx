import { useCallback, useEffect, useRef, type ReactNode } from "react";
import { AlertTriangle } from "lucide-react";
import FramedDialog from "../../shared/ui/FramedDialog";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";
import { useBulkDialogFocus } from "../store/useBulkDialogFocus";

interface Props {
  title: string;
  /** What it shows now: the focus goes back to the safe control when it changes. */
  phase: string;
  size: "s" | "m";
  /** The title wears the warning mark. */
  alert?: boolean;
  /** Why it cannot be closed for now. */
  lockedReason?: string;
  onClose: () => void;
  actions?: ReactNode;
  children: ReactNode;
}

/**
 * The frame of the bulk dialog, shared by the bulk actions and by the refused
 * archives: its backdrop, Escape, and the focus that lives in it while it is
 * open, first on the control marked `data-autofocus` (`useBulkDialogFocus`).
 */
export default function BulkDialogFrame({ title, phase, size, alert, lockedReason, onClose, actions, children }: Props) {
  const locked = lockedReason !== undefined;
  const boxRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key !== "Escape" || locked) return;
      // Pressed in a modal opened over it (the command palette): that one's.
      const over = e.target instanceof Element ? e.target.closest('[aria-modal="true"], dialog[open]') : null;
      if (over && !over.contains(boxRef.current)) return;
      // Consumed: a surface behind closes on its own Escape.
      e.preventDefault();
      onClose();
    }
    document.addEventListener("keydown", handleKey);
    return () => document.removeEventListener("keydown", handleKey);
  }, [locked, onClose]);
  const backdrop = useBackdropDismiss(onClose, !locked);
  const close = useCallback(() => {
    if (!locked) onClose();
  }, [locked, onClose]);
  const onKeyDown = useBulkDialogFocus(boxRef, phase, close);
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim"
      data-testid="bulk-action-backdrop"
      {...backdrop}
      onKeyDown={onKeyDown}
      // A press on the backdrop does not take the focus out of the dialog.
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) e.preventDefault();
      }}
    >
      <FramedDialog
        size={size}
        frameKey="bulk-action"
        boxRef={boxRef}
        role="dialog"
        aria-modal="true"
        tabIndex={-1}
        aria-label={title}
        onClick={(e) => e.stopPropagation()}
        data-testid="bulk-action-modal"
        icon={alert ? <AlertTriangle size={14} className="shrink-0 text-st-failed" aria-hidden /> : undefined}
        title={title}
        onClose={onClose}
        closeDisabledReason={lockedReason}
        bodyClassName="text-sm"
        actions={actions}
      >
        {children}
      </FramedDialog>
    </div>
  );
}
