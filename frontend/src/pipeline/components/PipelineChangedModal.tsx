import { useEffect } from "react";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";
import FramedDialog from "../../shared/ui/FramedDialog";

interface Props {
  open: boolean;
  pipelineName: string;
  onReload: () => void;
  onKeep: () => void;
}

export default function PipelineChangedModal({
  open,
  pipelineName,
  onReload,
  onKeep,
}: Props) {
  useEffect(() => {
    if (!open) return;
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") onKeep();
    }
    document.addEventListener("keydown", handleKey);
    return () => document.removeEventListener("keydown", handleKey);
  }, [open, onKeep]);

  const backdrop = useBackdropDismiss(onKeep);
  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim"
      data-testid="pipeline-changed-modal-backdrop"
      {...backdrop}
    >
      <FramedDialog
        size="s"
        frameKey="pipeline-changed"
        role="dialog"
        aria-label="Pipeline template updated"
        data-testid="pipeline-changed-modal"
        onClick={(e) => e.stopPropagation()}
        title="Pipeline template updated"
        onClose={onKeep}
        bodyClassName="flex flex-col gap-2 text-sm"
        actions={
          <>
            <button
              onClick={onKeep}
              className="cursor-pointer rounded-md border border-line-strong bg-surface-2 px-3 py-1.5 text-text-2 transition-colors hover:bg-hover text-xs"
              data-testid="pipeline-changed-keep"
            >
              Keep run version
            </button>
            <button
              onClick={onReload}
              className="cursor-pointer rounded-md bg-primary px-3 py-1.5 font-medium text-primary-ink transition-colors hover:bg-primary-hi text-xs"
              data-testid="pipeline-changed-reload"
            >
              Reload changes
            </button>
          </>
        }
      >
        <p className="m-0 text-text-2">
          The library version of{" "}
          <code className="rounded bg-surface-2 px-1 py-0.5 font-mono text-text">
            {pipelineName}
          </code>{" "}
          has changed since this run was created. Reload changes into this run?
        </p>
        <p className="m-0 text-text-3 text-xs">
          Keeping the run version leaves it diverged from the library — the
          pipeline star will show that state.
        </p>
      </FramedDialog>
    </div>
  );
}
