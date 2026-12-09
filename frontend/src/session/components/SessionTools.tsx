import { Copy, ExternalLink, FileUp, Maximize2, Minimize2 } from "lucide-react";
import { IconButton } from "../../shared/ui/kit";

/** #44: the exits of the enlarged terminal, named on its collapse button. */
export const COLLAPSE_LABEL = "Collapse terminal";
export const EXPAND_LABEL = "Expand terminal";

export interface SessionToolsProps {
  /** Import files from this machine into the node. Absent: no Import button. */
  onImport?: () => void;
  /** Why the node cannot receive files now: the button is off and says it. */
  importDisabledReason?: string | null;
  hasSelection: boolean;
  copyFeedback: "copied" | "failed" | null;
  onCopy: () => void;
  /** The keys that copy too, shown on the button (the terminal's own). */
  copyKbd?: string;
  expanded: boolean;
  onExpand?: () => void;
  /** The key that toggles the full screen, shown on its button in both states
   *  (the Agrandir shortcut, CORE-425). Absent: « Esc » on Collapse only (the
   *  support agent's terminal, which the shortcut does not aim at). */
  expandKbd?: string;
  /** The names of the full screen's two ways (the terminal's by default). */
  expandLabels?: { expand: string; collapse: string };
  /** Absent once there is no session left to open elsewhere. */
  onDetach?: () => void;
}

/**
 * The tools of a node's session — import, copy, full screen, the OS terminal —
 * the same buttons wherever they sit: the terminal's bar, or the row of the
 * `Terminal | Conversation` tabs, where they act on the tab on screen
 * (CORE-354).
 */
export default function SessionTools({
  onImport,
  importDisabledReason,
  hasSelection,
  copyFeedback,
  onCopy,
  copyKbd = "Ctrl+Shift+C",
  expanded,
  onExpand,
  expandKbd,
  expandLabels = { expand: EXPAND_LABEL, collapse: COLLAPSE_LABEL },
  onDetach,
}: SessionToolsProps) {
  const copyLabel =
    copyFeedback === "copied"
      ? "Copied"
      : copyFeedback === "failed"
        ? `Copy failed: select and press ${copyKbd}`
        : "Copy selection";
  return (
    <>
      {onImport && (
        <IconButton
          icon={FileUp}
          size="sm"
          label={importDisabledReason ?? "Import files into this node"}
          aria-disabled={importDisabledReason ? true : undefined}
          data-testid="term-import"
          onClick={() => {
            if (!importDisabledReason) onImport();
          }}
        />
      )}
      {/* #772: copy the browser-side selection. */}
      <IconButton
        icon={Copy}
        size="sm"
        label={copyLabel}
        kbd={copyFeedback ? undefined : copyKbd}
        disabled={!hasSelection}
        data-testid="term-copy"
        data-feedback={copyFeedback ?? undefined}
        onClick={onCopy}
      />
      {onExpand && (
        <IconButton
          icon={expanded ? Minimize2 : Maximize2}
          size="sm"
          label={expanded ? expandLabels.collapse : expandLabels.expand}
          kbd={expandKbd ?? (expanded ? "Esc" : undefined)}
          data-testid="term-expand"
          onClick={onExpand}
        />
      )}
      {/* No session to attach to once the pane is frozen — offering the button
          would be an action that can only fail. */}
      {onDetach && (
        <IconButton icon={ExternalLink} size="sm" label="Detach to OS terminal" data-testid="term-detach" onClick={onDetach} />
      )}
    </>
  );
}
