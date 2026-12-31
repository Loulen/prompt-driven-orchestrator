import { useLayoutEffect, useRef, type MouseEvent, type ReactNode } from "react";
import { LoaderCircle, X } from "lucide-react";
import { Tooltip } from "../../shared/ui/kit";

export interface BulkAction {
  key: string;
  label: string;
  icon?: ReactNode;
  /** Its shortcut, after its name in the tooltip. */
  kbd?: string;
  /** A second line in its tooltip: what it takes, what it leaves. */
  description?: string;
  /** How many items it takes, shown beside its icon. */
  count?: number;
  /** Its batch is under way: a spinner and « 2/6 » in its place, inert; its label says it too. */
  progress?: { done: number; total: number };
  /** Red on hover for a destructive action (Delete). */
  destructive?: boolean;
  /** Greyed + non-clickable when no selected item is a valid target. */
  disabled?: boolean;
  /**
   * Why the caller may make it on none of the selected items (CORE-205):
   * greyed (`aria-disabled`), inert, its tooltip saying this sentence.
   */
  disabledReason?: string;
  onClick: (e: MouseEvent<HTMLButtonElement>) => void;
}

interface Props {
  count: number;
  /** Selected items that are live, in words too ("2 live runs"). */
  live?: { count: number; note: string } | null;
  actions: BulkAction[];
  onClear: () => void;
  /** `pane`: over the foot of its list (the left panel). `viewport`: over the whole window. */
  placement?: "pane" | "viewport";
  /** The actions' names next to their icons (a bar of one or two actions). */
  labelled?: boolean;
}

/** One action of the bar, or of a group's header: its icon, with its number or its progress beside it, or its name (`labelled`). */
export function BulkButton({ action: a, labelled }: { action: BulkAction; labelled?: boolean }) {
  const busy = a.progress !== undefined;
  const inert = busy || a.disabledReason !== undefined;
  const wide = labelled || busy || a.count !== undefined;
  const figure = a.progress ? `${a.progress.done}/${a.progress.total}` : a.count;
  return (
    <Tooltip label={a.label} kbd={a.kbd} description={a.disabledReason ?? a.description} disabled={labelled && !a.disabledReason}>
      <button
        type="button"
        disabled={a.disabled && !inert}
        aria-disabled={inert || undefined}
        aria-busy={busy || undefined}
        onClick={inert ? undefined : a.onClick}
        aria-label={labelled ? undefined : a.label}
        data-testid={`bulk-action-${a.key}`}
        className={
          wide
            ? `d-btn d-btn--ghost d-btn--sm${a.destructive ? " d-btn--danger" : ""}`
            : `d-icon${a.destructive ? " d-icon--danger" : ""}`
        }
      >
        {busy ? <LoaderCircle size={14} strokeWidth={1.5} className="d-spin" aria-hidden /> : a.icon}
        {labelled && a.label}
        {figure !== undefined && <span className="lp-num">{figure}</span>}
      </button>
    </Tooltip>
  );
}

/** The bar goes with the focus on one of its buttons: the focus goes to its list, not to the page. */
function useFocusToListOnLeave() {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const bar = ref.current;
    return () => {
      if (!bar?.contains(document.activeElement)) return;
      const list = bar.closest(".lp-pane")?.querySelector<HTMLElement>(".lp-scroll");
      queueMicrotask(() => {
        const at = document.activeElement;
        if (list?.isConnected && (at === null || at === document.body)) list.focus({ preventScroll: true });
      });
    };
  }, []);
  return ref;
}

/**
 * The floating bar of the multi-select (#577): a 28 px pill with the count,
 * the live ones, the valid actions as icons named in their tooltips, and
 * Clear. Purely presentational: each caller (Runs / Triggers / Pipelines)
 * owns which actions it passes and what they do. With nothing selected, it
 * shows the progress of the batches under way alone.
 */
export default function BulkActionBar({ count, live, actions, onClear, placement = "pane", labelled }: Props) {
  const ref = useFocusToListOnLeave();
  const selecting = count > 0;
  const shown = selecting ? actions : actions.filter((a) => a.progress);
  return (
    <div
      ref={ref}
      role="toolbar"
      aria-label="Bulk actions"
      data-testid="bulk-action-bar"
      className="lp-bulk"
      style={placement === "viewport" ? { position: "fixed", bottom: "var(--g-7)" } : undefined}
    >
      {selecting && (
        <span className="lp-bulk__count" data-testid="bulk-count">
          <span className="lp-num">{count}</span> <span className="d-sr">selected</span>
          {live && live.count > 0 && (
            <Tooltip label={live.note}>
              <span className="lp-bulk__live" data-testid="bulk-note" aria-label={live.note}>
                <LoaderCircle size={11} strokeWidth={2} aria-hidden />
                {live.count}
              </span>
            </Tooltip>
          )}
        </span>
      )}
      {selecting && shown.length > 0 && <span className="lp-bulk__sep" aria-hidden="true" />}
      <span className="lp-bulk__acts">
        {shown.map((a) => (
          <BulkButton key={a.key} action={a} labelled={labelled} />
        ))}
      </span>
      {selecting && <span className="lp-bulk__sep" aria-hidden="true" />}
      {selecting && (
        <Tooltip label="Clear selection">
          <button type="button" onClick={onClear} aria-label="Clear selection" data-testid="bulk-clear" className="d-icon">
            <X size={14} strokeWidth={1.5} aria-hidden />
          </button>
        </Tooltip>
      )}
    </div>
  );
}
