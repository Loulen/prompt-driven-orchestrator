/**
 * What an archive says at its end (CORE-771), one message per gesture: a
 * success always, even instant (« 3 runs archived », « Show »), added up with
 * the previous one while that one is still on screen; a failure with the
 * daemon's reason; a work not retained in a dialog, or in a message that stays
 * (« Review ») when a dialog would get in the way of what the person does.
 */
import { create } from "zustand";
import type { BulkItemResult } from "../../../lib/bulk";
import { isTyping } from "../../../shared/lib/shortcuts";
import { showToast, useToasts, type ToastAction } from "../../../shared/ui/toast";

export interface ArchiveOutcome {
  /** Every Run that left, children included. */
  archived: string[];
  /** The Runs the daemon refused: archiving them would lose their work. */
  refused: BulkItemResult[];
  /** The Runs any other error kept in the list. */
  failed: BulkItemResult[];
}

interface OutcomeState {
  /** The refused Runs the dialog is open on. */
  review: BulkItemResult[] | null;
  /** « Show »: how many times it asked for the section Archived, how many the list answered, and when it last asked. */
  show: { asked: number; answered: number; at: number };
}

const NEVER_SHOWN: OutcomeState["show"] = { asked: 0, answered: 0, at: 0 };

export const useArchiveOutcome = create<OutcomeState>(() => ({ review: null, show: NEVER_SHOWN }));

/** The last success, while its message may still be on screen. */
let lastSuccess: { toast: number; count: number } | null = null;
/** The messages that wait for their « Review ». */
let parked: { toast: number; refused: BulkItemResult[] }[] = [];

const onScreen = (toast: number) => useToasts.getState().toasts.some((t) => t.id === toast);

const SHOW: ToastAction = {
  label: "Show",
  run: () => useArchiveOutcome.setState((s) => ({ show: { ...s.show, asked: s.show.asked + 1, at: Date.now() } })),
};

/** The list opened the section Archived and scrolled to it: « Show » is answered. */
export function archivedShown(): void {
  useArchiveOutcome.setState((s) => ({ show: { ...s.show, answered: s.show.asked } }));
}

/** « 5 runs archived, 1 would lose work, 1 failed »: the parts that count something. */
function sentence(parts: [count: number, what: string][]): string {
  return parts
    .filter(([count]) => count > 0)
    .map(([count, what], i) => (i === 0 ? `${count} run${count === 1 ? "" : "s"} ${what}` : `${count} ${what}`))
    .join(", ");
}

/** Whether a dialog that opens by itself would take a key or a dialog from the person. */
function wouldIntrude(): boolean {
  // Its own dialog, asked for but not drawn yet.
  if (useArchiveOutcome.getState().review !== null) return true;
  if (document.querySelector('[aria-modal="true"], dialog[open]')) return true;
  const focused = document.activeElement;
  // A mounted page's frame: what is typed there cannot be seen from here.
  return focused instanceof HTMLIFrameElement || isTyping(focused);
}

function saySuccess(count: number) {
  const before = lastSuccess && onScreen(lastSuccess.toast) ? lastSuccess : null;
  const total = count + (before?.count ?? 0);
  const toast = showToast(
    { kind: "success", message: sentence([[total, "archived"]]), action: SHOW },
    { replaces: before?.toast },
  );
  lastSuccess = { toast, count: total };
}

export function sayArchiveOutcome({ archived, refused, failed }: ArchiveOutcome): void {
  const park = refused.length > 0 && wouldIntrude();
  if (failed.length > 0 || park) {
    const lone = failed.length === 1 && archived.length === 0 && !park;
    const summary = sentence([
      [archived.length, "archived"],
      [park ? refused.length : 0, "would lose work"],
      [failed.length, "failed"],
    ]);
    const reason = failed[0]?.error;
    const toast = showToast({
      kind: park ? "warning" : "error",
      title: lone ? "Archiving run failed" : undefined,
      message: lone ? (reason ?? "unknown error") : reason ? `${summary}: ${reason}` : summary,
      detail: failed.length > 1 ? `${summary}\n${failed.map((f) => `${f.label}: ${f.error}`).join("\n")}` : undefined,
      action: park
        ? { label: "Review", run: () => review(refused) }
        : archived.length > 0
          ? SHOW
          : undefined,
      persistent: park,
    });
    if (park) parked = [...parked.filter((p) => onScreen(p.toast)), { toast, refused }];
  } else if (archived.length > 0) {
    saySuccess(archived.length);
  }
  if (refused.length > 0 && !park) review(refused);
}

function review(refused: BulkItemResult[]) {
  useArchiveOutcome.setState({ review: refused });
}

/** The dialog on the refused Runs closes. */
export function closeReview(): void {
  useArchiveOutcome.setState({ review: null });
}

/** `runIds` are archived again: a message still asking to review one of them is out of date. */
export function dropReviews(runIds: readonly string[]): void {
  const again = new Set(runIds);
  const waiting = parked.filter((p) => onScreen(p.toast));
  parked = [];
  for (const { toast, refused } of waiting) {
    const left = refused.filter((item) => !again.has(item.id));
    if (left.length === refused.length) parked.push({ toast, refused });
    else if (left.length === 0) useToasts.getState().dismiss(toast);
    else {
      const next = showToast(
        {
          kind: "warning",
          message: sentence([[left.length, "would lose work"]]),
          action: { label: "Review", run: () => review(left) },
          persistent: true,
        },
        { replaces: toast },
      );
      parked.push({ toast: next, refused: left });
    }
  }
}

/** Forget every message and the dialog (tests). */
export function resetArchiveOutcome(): void {
  lastSuccess = null;
  parked = [];
  useArchiveOutcome.setState({ review: null, show: NEVER_SHOWN });
}
