import type { ReactNode } from "react";
import { useSessionLaunch } from "../store/useSessionLaunch";
import { useStandingSession } from "../store/useStandingSession";
import { useTerminalZoom } from "../store/useTerminalZoom";
import { terminalFontFactor } from "../model/terminalZoom";
import "../../run/components/inspector.css";
import { lazyView } from "../../shared/lib/lazyView";

const TmuxTerminal = lazyView(() => import("./TmuxTerminal"));

export interface SessionTerminalProps {
  /** The session's id: its tmux session's name (a Session hébergée's `id`,
   *  or any other session the daemon holds). */
  session: string;
  /** The name its toolbar shows in place of the session's. The core's own (the
   *  support agent): not in the extensions' contract. */
  sessionLabel?: string;
  /** A zoom the host imposes, as a factor (`1`: none), multiplied with the
   *  session's Zoom du terminal. */
  zoom?: number;
  /** At the head of the toolbar, in place of the connection dot. */
  toolbarIdentity?: ReactNode;
  /** At the right of the toolbar, before Copy. */
  toolbarActions?: ReactNode;
  /** At the very end of the toolbar, after a separator. The core's own (the
   *  support agent's « End session »): not in the extensions' contract. */
  toolbarEnd?: ReactNode;
  /** Shows the « collapse » button instead of « expand ». */
  expanded?: boolean;
  /** Adds the expand button to the toolbar. */
  onExpand?: () => void;
  /** Whether a live socket is open on the session. */
  onLiveSocketChange?: (live: boolean) => void;
  /** Whether this browser only watches (another Poste pilots). */
  onSpectatingChange?: (spectating: boolean) => void;
}

/**
 * The session terminal `@pdo/extension-ui` hands to the extensions (CORE-124):
 * the core's own, for any session by its id. Poste, Pilote, Spectateur and
 * Prise de main, resizing and reconnection are the core's; its text follows
 * the session's Zoom du terminal, live, times the zoom the host imposes. A
 * Session hébergée is connected to once it is started, and anew when it is
 * relaunched after it ended or resumes after it was set aside. One an earlier
 * version opened is followed to the Run its relaunch opens.
 */
export default function SessionTerminal({ session: named, zoom = 1, ...rest }: SessionTerminalProps) {
  const session = useStandingSession(named);
  const { zoom: sessionZoom } = useTerminalZoom(session);
  const { unattached, count } = useSessionLaunch(session);
  return (
    <TmuxTerminal
      key={`${session}:${count}`}
      session={session}
      fontScale={terminalFontFactor(sessionZoom, zoom)}
      unattached={unattached}
      {...rest}
    />
  );
}
