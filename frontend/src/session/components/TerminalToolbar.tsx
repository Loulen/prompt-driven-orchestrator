import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { Eye, Hand, Keyboard, Lock, type LucideIcon } from "lucide-react";
import { Tooltip } from "../../shared/ui/kit";
import SessionTools from "./SessionTools";
import SessionChip from "./SessionChip";
import {
  TAKE_CONTROL_LABEL,
  TAKEN_OVER_NOTICE,
  watchedLabel,
} from "../model/terminalRole";

interface Props {
  session: string;
  /** The name shown for the session when its own is the executing Run's (the
   *  support agent, known by its person's). Absent: `session`. */
  sessionLabel?: string;
  /** The terminal's identity as text (« <Run> › <node | Manager | Shell> »),
   *  shown in place of the session name, which moves to a chip (tooltip and
   *  copy); with an `identity`, only the chip shows. Absent: the session name
   *  stays the title (the support agent, a hosted session). */
  title?: string;
  /** The connection's dot, kept for the callers; the bar names the mode instead. */
  dotClass?: string;
  statusLabel: string;
  connected: boolean;
  /** #870: this browser watches another poste's terminal. */
  spectating: boolean;
  /** Set when this browser may never take control (it may read the session, not
   *  attach to it): the sentence of that refusal. « Take control » stays,
   *  greyed, and says it. */
  takeControlRefusal?: string;
  takenOver: boolean;
  /** #867: other postes watching this browser's terminal. */
  watchers: number;
  hasSelection: boolean;
  copyFeedback: "copied" | "failed" | null;
  expanded: boolean;
  /** Absent once the pane is frozen: there is no session left to detach. */
  onDetach?: () => void;
  onExpand?: () => void;
  /** See `SessionToolsProps.expandKbd`. */
  expandKbd?: string;
  onCopy: () => void;
  onTakeControl: () => void;
  /** #44: the node's identity, at the head of the toolbar, in place of the
   *  connection dot (the « attached · live » badge still says how the socket is
   *  doing). */
  identity?: ReactNode;
  /** #44: extra gestures at the right of the toolbar, before Copy, followed by
   *  a separator. */
  actions?: ReactNode;
  /** The last gesture of the toolbar, after every tool and a separator
   *  (the support agent's « End session »). */
  end?: ReactNode;
  /** Import files from this machine into the node. Absent: no Import button. */
  onImport?: () => void;
  /** Why the node cannot receive files now: the button is off and says it. */
  importDisabledReason?: string | null;
  /** CORE-354: where the tools (import, copy, full screen, OS terminal) go
   *  instead of this bar — the row of the node panel's tabs. `null`: that row
   *  is not laid out yet, the tools wait for it. Absent: they stay here. */
  toolsTarget?: HTMLElement | null;
}

export { COLLAPSE_LABEL, EXPAND_LABEL } from "./SessionTools";

/**
 * The mode the bar names: who drives the session, or why nobody does. Alone on
 * the terminal there is no role (ADR-0075 §1, CORE-223): the pilot is named only
 * while another poste watches; otherwise the bar shows the connection tag.
 */
function modeOf(
  connected: boolean,
  spectating: boolean,
  statusLabel: string,
  watchers: number,
): { icon: LucideIcon; role: "pilot" | "spectator" | null } {
  if (spectating) return { icon: Eye, role: "spectator" };
  if (connected && statusLabel === "attached · live" && watchers > 0) return { icon: Keyboard, role: "pilot" };
  return { icon: connected ? Keyboard : Lock, role: null };
}

/**
 * Who drives the session, as a chip with a ruby accent: the pilot reads « You
 * pilot » and how many watch; a spectator reads « Watching » and takes control
 * from the chip itself (#867, #870). A solo pilot gets no chip (CORE-223).
 */
function RoleChip({
  role,
  watchers,
  onTakeControl,
  takeControlRefusal,
}: {
  role: "pilot" | "spectator";
  watchers: number;
  onTakeControl: () => void;
  takeControlRefusal?: string;
}) {
  if (role === "pilot") {
    return (
      <span className="ri-term-bar__role" data-role="pilot" data-testid="term-mode">
        <span className="ri-term-bar__role-dot" aria-hidden />
        <span>You pilot</span>
        {/* #867: the pilot knows it is watched. The chip only exists while
            watched (CORE-223), so the count always follows the rule. */}
        <span className="ri-term-bar__role-sep" aria-hidden />
        <Tooltip label={watchedLabel(watchers)}>
          <span className="ri-term-bar__role-part" data-testid="term-watchers" aria-label={watchedLabel(watchers)} role="status">
            <Eye size={11} strokeWidth={1.5} aria-hidden />
            {watchers} watching
          </span>
        </Tooltip>
      </span>
    );
  }
  return (
    <span className="ri-term-bar__role" data-role="spectator" data-testid="term-mode">
      <span className="ri-term-bar__role-part">
        <Eye size={11} strokeWidth={1.5} aria-hidden />
        Watching
      </span>
      <span className="ri-term-bar__role-sep" aria-hidden />
      {/* #870: a spectator takes control in one click. Refused, the gesture
          stays visible, greyed, and its tooltip says why. */}
      {takeControlRefusal ? (
        <Tooltip label={TAKE_CONTROL_LABEL} description={takeControlRefusal}>
          <button
            type="button"
            className="ri-term-bar__role-action"
            data-testid="term-take-control"
            aria-disabled
            onClick={(e) => e.preventDefault()}
          >
            <Hand size={11} strokeWidth={1.5} aria-hidden />
            {TAKE_CONTROL_LABEL}
          </button>
        </Tooltip>
      ) : (
        <button type="button" className="ri-term-bar__role-action" data-testid="term-take-control" onClick={onTakeControl}>
          <Hand size={11} strokeWidth={1.5} aria-hidden />
          {TAKE_CONTROL_LABEL}
        </button>
      )}
    </span>
  );
}

/**
 * The terminal's session bar, inside its always-dark screen: the mode icon,
 * the session, who drives it (the pilot / spectator chip) or why nobody does,
 * then the tools.
 */
export default function TerminalToolbar({
  session,
  sessionLabel = session,
  title,
  statusLabel,
  connected,
  spectating,
  takeControlRefusal,
  takenOver,
  watchers,
  hasSelection,
  copyFeedback,
  expanded,
  onDetach,
  onExpand,
  expandKbd,
  onCopy,
  onTakeControl,
  identity,
  actions,
  end,
  onImport,
  importDisabledReason,
  toolsTarget,
}: Props) {
  const mode = modeOf(connected, spectating, statusLabel, watchers);
  const tools = (
    <SessionTools
      onImport={onImport}
      importDisabledReason={importDisabledReason}
      hasSelection={hasSelection}
      copyFeedback={copyFeedback}
      onCopy={onCopy}
      expanded={expanded}
      onExpand={onExpand}
      expandKbd={expandKbd}
      onDetach={onDetach}
    />
  );
  return (
    <div className="ri-term-bar" data-testid="term-toolbar">
      {identity ? (
        <>
          {identity}
          <span className="ri-term-bar__sep" aria-hidden />
        </>
      ) : (
        <mode.icon size={12} strokeWidth={1.5} aria-hidden />
      )}
      {title ? (
        <>
          {/* « Identité du terminal »: the session name is a technical id, a chip. */}
          {!identity && (
            <span className="ri-term-bar__title" data-testid="term-title" title={title}>
              {title}
            </span>
          )}
          <SessionChip session={session} />
          <span className="ri-term-bar__fill" />
        </>
      ) : (
        <span className="ri-term-bar__session" title={sessionLabel} data-testid="term-session-name">
          {sessionLabel}
        </span>
      )}
      {mode.role ? (
        <RoleChip
          role={mode.role}
          watchers={watchers}
          onTakeControl={onTakeControl}
          takeControlRefusal={takeControlRefusal}
        />
      ) : (
        <span className="ri-term-bar__tag" data-testid="term-mode">
          {statusLabel}
        </span>
      )}
      {/* #870: brief, non-blocking — the former pilot learns why its keys
          stopped reaching the pane. « Take control » stays in the chip. */}
      {spectating && takenOver && (
        <span className="ri-term-bar__notice" data-testid="term-taken-over" role="status">
          {TAKEN_OVER_NOTICE}
        </span>
      )}
      <span className="ri-term-bar__tools">
        {actions && (
          <>
            {actions}
            <span className="ri-term-bar__sep" aria-hidden />
          </>
        )}
        {toolsTarget === undefined ? tools : toolsTarget && createPortal(tools, toolsTarget)}
        {end && (
          <>
            <span className="ri-term-bar__sep" aria-hidden />
            {end}
          </>
        )}
      </span>
    </div>
  );
}
