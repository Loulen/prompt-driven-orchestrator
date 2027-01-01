import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { AlertTriangle, Loader2 } from "lucide-react";
import { runBulk, type BulkItem, type BulkItemResult, type BulkOutcome } from "../../lib/bulk";
import { escapeForALayer } from "../../shared/ui/escapeForALayer";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";
import { giveFocusBack } from "../../shared/ui/kit/focusGivenBack";
import { keepTabInside } from "../../shared/ui/kit/focusTrap";
import FramedDialog from "../../shared/ui/FramedDialog";
import { Button } from "../../shared/ui/kit";

/**
 * A refusal the user may override, told apart from a failure in the result:
 * the result says « N <doneWord>, M refused », renders the refused items with
 * the caller's `render`, and offers the override on the refused items only.
 */
export interface BulkRefusal {
  /** Whether a failure's cause is such a refusal. */
  isRefused: (cause: unknown) => boolean;
  /** The word of a success in the result's title. */
  doneWord: string;
  /** The result's body for the refused items. */
  render: (refused: BulkItemResult[]) => ReactNode;
  /** The override's label, the count of refused items after it. */
  overrideLabel: string;
  /** Present-progressive verb while the override runs. */
  overrideRunningLabel: string;
  /** The override's per-item call. */
  override: (id: string) => Promise<void>;
}

interface Props {
  /** Confirm-dialog heading, e.g. "Cleanup 3 runs?". */
  title: string;
  /** Confirm-dialog body — the domain copy incl. any running-runs caveat. */
  description: ReactNode;
  /** Confirm button label, e.g. "Delete". */
  confirmLabel: string;
  /** Red confirm button for a destructive action. */
  destructive?: boolean;
  /**
   * Skip the confirm step and start running immediately (reversible actions:
   * Pause / Enable / Disable / Duplicate). The modal then shows only progress,
   * and a result only if something failed.
   */
  skipConfirm?: boolean;
  /** Present-progressive verb shown while running, e.g. "Cleaning up". */
  runningLabel: string;
  items: BulkItem[];
  /** The per-item call; a rejection becomes a partial failure, never aborts. */
  run: (id: string) => Promise<void>;
  /** Cancel (confirm phase) or dismiss (result phase). */
  onClose: () => void;
  /** Called once the run settles — the parent deselects the succeeded ids so a
   *  partial failure leaves exactly the failed rows selected for a retry. */
  onSettled: (outcome: BulkOutcome) => void;
  /** The failures the user may override, kept apart in the result. */
  refusal?: BulkRefusal;
}

/** The result's title: « 2 done, 1 failed », or with a refusal « 2 archived, 1 refused, 1 failed ». */
function resultTitle(outcome: BulkOutcome, refused: BulkItemResult[], refusal: BulkRefusal | undefined): string {
  if (!refusal) return `${outcome.succeeded.length} done, ${outcome.failed.length} failed`;
  const failed = outcome.failed.length - refused.length;
  const parts = [`${outcome.succeeded.length} ${refusal.doneWord}`];
  if (refused.length > 0) parts.push(`${refused.length} refused`);
  if (failed > 0) parts.push(`${failed} failed`);
  return parts.join(", ");
}

type Phase = "confirm" | "running" | "result";

/** Whether `target` is in a dialog opened over `box` (the command palette), whose focus and keys are its own. */
const inAnotherDialog = (target: EventTarget | null, box: HTMLElement) => {
  const dialog = target instanceof Element ? target.closest('dialog, [role="dialog"]') : null;
  return dialog !== null && !dialog.contains(box);
};

/**
 * The confirm → progress → result modal for one bulk action (#577). A single
 * component covers both flows: destructive actions open on "confirm"; reversible
 * ones (`skipConfirm`) open straight into "running". On an all-success run it
 * auto-closes; on a partial failure it stops on "result" so "N done, M failed:
 * …" is never swallowed. The parent mounts it only while an action is pending
 * (mount == active), so no `open` prop is needed. A `refusal` keeps the
 * failures the user may override apart (« 2 archived, 2 refused »), with an
 * override acting on them only.
 *
 * The keyboard is the window's while it is open: the focus comes in at the
 * opening, on Cancel (never on the action), Tab stays inside, Escape never
 * reaches the list behind, whose selection it would clear. Closing gives the
 * focus back to what opened it, else to the list.
 */
export default function BulkActionModal({
  title,
  description,
  confirmLabel,
  destructive = false,
  skipConfirm = false,
  runningLabel,
  items,
  run,
  onClose,
  onSettled,
  refusal,
}: Props) {
  const [phase, setPhase] = useState<Phase>(skipConfirm ? "running" : "confirm");
  // The total is fixed when the action starts (runBulk reports it); the parent's
  // live list may shrink while it runs (e.g. archived Runs drop out of Cleanup, CORE-299).
  const [progress, setProgress] = useState({ done: 0, total: items.length });
  const onProgress = useCallback(
    (done: number, total: number) => setProgress({ done, total }),
    [],
  );
  const [outcome, setOutcome] = useState<BulkOutcome | null>(null);
  // Guards the executor against a double-invoke (React strict-mode effects, or a
  // double confirm click) — refs persist across a strict remount.
  const startedRef = useRef(false);

  // Apply the settled outcome: always drop the succeeded ids from the selection
  // (so a partial failure leaves exactly the failed rows selected for a retry),
  // then auto-close on full success or stop on the result screen on any failure.
  // The plain failures of the first round, kept on screen through the override.
  const carriedRef = useRef<BulkItemResult[]>([]);
  const settle = useCallback(
    (settled: BulkOutcome) => {
      onSettled(settled);
      const carried = carriedRef.current;
      const result =
        carried.length === 0
          ? settled
          : { total: settled.total + carried.length, succeeded: settled.succeeded, failed: [...settled.failed, ...carried] };
      if (result.failed.length === 0) {
        onClose();
      } else {
        setOutcome(result);
        setPhase("result");
      }
    },
    [onSettled, onClose],
  );

  // Kick the executor. `onProgress` is passed as a progress callback (not called in
  // an effect body), and `settle` runs only after the run awaits — so neither the
  // confirm-click path nor the skipConfirm effect setStates synchronously.
  const execute = useCallback(
    (list: BulkItem[], fn: (id: string) => Promise<void>) => {
      setPhase("running");
      void runBulk(list, fn, onProgress).then(settle);
    },
    [onProgress, settle],
  );
  const begin = useCallback(() => {
    if (startedRef.current) return;
    startedRef.current = true;
    execute(items, run);
  }, [items, run, execute]);

  const refused = outcome && refusal ? outcome.failed.filter((f) => refusal.isRefused(f.cause)) : [];
  const plainFailures = outcome ? outcome.failed.filter((f) => !refused.includes(f)) : [];
  // The override runs once, on the refused items only.
  const overriddenRef = useRef(false);
  const [overriding, setOverriding] = useState(false);
  const override = () => {
    if (!refusal || refused.length === 0 || overriddenRef.current) return;
    overriddenRef.current = true;
    carriedRef.current = plainFailures;
    setOverriding(true);
    execute(
      refused.map(({ id, label }) => ({ id, label })),
      refusal.override,
    );
  };

  useEffect(() => {
    // Reversible actions start immediately; the phase was already seeded to
    // "running", so no synchronous setState is needed here.
    if (!skipConfirm || startedRef.current) return;
    startedRef.current = true;
    void runBulk(items, run, onProgress).then(settle);
    // Run once on mount.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const boxRef = useRef<HTMLDivElement>(null);
  /** The button that closes: Cancel, then the result's Close. None mid-run. */
  const closeRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const box = boxRef.current;
    // A batch that succeeded clears the selection: the bulk bar leaves with the
    // button that opened the window, an archived or deleted row with itself.
    const list = box?.closest(".lp-pane")?.querySelector<HTMLElement>(".lp-scroll");
    return () => {
      const active = document.activeElement;
      if (active && active !== document.body && !box?.contains(active)) return;
      giveFocusBack(opener?.isConnected ? opener : list);
    };
  }, []);
  // Each phase replaces the buttons, the focused one with them.
  useEffect(() => {
    const box = boxRef.current;
    if (box && !inAnotherDialog(document.activeElement, box)) (closeRef.current ?? box).focus({ preventScroll: true });
  }, [phase]);

  // In the capture phase: before the list, wherever the focus is.
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      const box = boxRef.current;
      if (!box || inAnotherDialog(e.target, box)) return;
      if (e.key === "Tab") keepTabInside(e, box);
      if (e.key !== "Escape" || escapeForALayer(e)) return;
      e.preventDefault();
      e.stopPropagation();
      // Escape aborts the confirm and dismisses the result — never mid-run.
      if (phase !== "running") onClose();
    }
    document.addEventListener("keydown", handleKey, true);
    return () => document.removeEventListener("keydown", handleKey, true);
  }, [phase, onClose]);

  const shownTitle =
    phase === "result" && outcome
      ? resultTitle(outcome, refused, refusal)
      : phase === "running"
        ? `${overriding && refusal ? refusal.overrideRunningLabel : runningLabel}…`
        : title;
  const backdrop = useBackdropDismiss(onClose, phase !== "running");
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim"
      data-testid="bulk-action-backdrop"
      {...backdrop}
    >
      <FramedDialog
        size={refusal ? "m" : "s"}
        frameKey="bulk-action"
        boxRef={boxRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={shownTitle}
        onClick={(e) => e.stopPropagation()}
        data-testid="bulk-action-modal"
        icon={(phase === "confirm" && destructive) || phase === "result" ? <AlertTriangle size={14} className="shrink-0 text-st-failed" aria-hidden /> : undefined}
        title={shownTitle}
        onClose={onClose}
        closeDisabledReason={phase === "running" ? "Wait for the end of the batch" : undefined}
        bodyClassName="text-sm"
        actions={
          phase === "confirm" ? (
            <>
              <button
                ref={closeRef}
                onClick={onClose}
                data-testid="bulk-cancel"
                className="cursor-pointer rounded-md border border-line-strong bg-surface-2 px-3 py-1.5 text-text-2 transition-colors hover:bg-hover text-xs"
              >
                Cancel
              </button>
              <button
                onClick={begin}
                data-testid="bulk-confirm"
                className={`cursor-pointer rounded-md px-3 py-1.5 text-primary-ink transition-colors ${
                  destructive ? "bg-st-failed hover:bg-st-failed/80" : "bg-primary text-primary-ink hover:bg-primary-hi"
                } text-xs`}
              >
                {confirmLabel}
              </button>
            </>
          ) : phase === "result" && outcome ? (
            <>
              <Button ref={closeRef} size="sm" onClick={onClose} data-testid="bulk-result-close">
                Close
              </Button>
              {refusal && refused.length > 0 && !overriding && (
                <Button tone="danger" size="sm" onClick={override} data-testid="bulk-override">
                  {refusal.overrideLabel} ({refused.length})
                </Button>
              )}
            </>
          ) : undefined
        }
      >
        {phase === "confirm" && <div className="text-text-3 text-xs">{description}</div>}

        {phase === "running" && (
          <div className="flex flex-col items-center gap-3 py-2" data-testid="bulk-progress">
            <Loader2 size={20} className="animate-spin text-primary" />
            <div className="text-text-2 text-sm">
              {overriding && refusal ? refusal.overrideRunningLabel : runningLabel}… {progress.done}/{progress.total}
            </div>
          </div>
        )}

        {phase === "result" && refusal && refused.length > 0 && (
          <div className="flex flex-col gap-2" data-testid="bulk-refused">
            {refusal.render(refused)}
          </div>
        )}

        {phase === "result" && plainFailures.length > 0 && (
          <ul
            className="m-0 max-h-40 overflow-y-auto rounded border border-st-failed/40 bg-st-failed/10 px-2 py-1.5 text-text-2 text-xs"
            data-testid="bulk-failures"
          >
            {plainFailures.map((f) => (
              <li key={f.id} className="truncate">
                <span className="font-medium text-text">{f.label}</span>
                {f.error ? <span className="text-text-3"> — {f.error}</span> : null}
              </li>
            ))}
          </ul>
        )}
      </FramedDialog>
    </div>
  );
}
