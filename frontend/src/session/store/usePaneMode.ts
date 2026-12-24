import { useCallback, useEffect, useState } from "react";
import { fetchPane } from "../api/sessions";
import {
  REAPED_STATUSES,
  type FrozenPane,
  type PaneMode,
  type PaneSource,
} from "../model/terminalPane";
import { isLive } from "../model/terminalConnection";

/**
 * Whether a terminal attaches live or shows the pane the daemon froze (#617).
 *
 * Decided **once per session identity**, not on every status change: a node that
 * settles under the user's eyes keeps the live buffer it already has (the daemon
 * may not even have frozen the snapshot yet), while a node opened after it
 * settled reads the snapshot. A retry spawns a new iteration — a new session name
 * — so the live path is re-entered there, which is what this re-decision is for.
 *
 * A node that runs again at the same iteration (stopped, then its Run reopened)
 * keeps its session name: its live status alone takes the terminal off the
 * snapshot. Straight to the attach, never through the probe: reading the pane of
 * a live node whose session is not up yet makes the daemon launch its agent.
 *
 * `reprobe` takes a live terminal back to the probe: for the node that settled
 * under the user's eyes once its socket fell. The daemon froze the pane before
 * it killed the session, so the snapshot is there to read — instead of a live
 * xterm showing tmux's `[exited]` and a « disconnected » badge.
 */
export function usePaneMode(
  session: string,
  status: string | undefined,
  paneSource: PaneSource | undefined,
  /** The session is stopped whatever the status says (a node set aside, ADR-0133): read its pane. */
  held = false,
): { mode: PaneMode; frozen: FrozenPane | null; reprobe: () => void } {
  const reaped =
    paneSource !== undefined &&
    ((status !== undefined && REAPED_STATUSES.has(status)) || held);

  const [frozen, setFrozen] = useState<FrozenPane | null>(null);
  const [mode, setMode] = useState<PaneMode>(reaped ? "probing" : "live");
  // Decided again when the session is held or let go: set aside, then resumed.
  const identity = `${session}${held ? "|held" : ""}`;
  const [decidedFor, setDecidedFor] = useState(identity);
  if (decidedFor !== identity) {
    setDecidedFor(identity);
    setMode(reaped ? "probing" : "live");
    setFrozen(null);
  } else if (mode !== "live" && !held && isLive(status)) {
    setMode("live");
    setFrozen(null);
  }

  // #617: read the frozen pane before opening any socket. `GET …/pane` answers
  // `live` when the session is somehow still up (then we attach as usual) and
  // `snapshot` for the reaped-and-frozen case this exists for. It never resurrects
  // a terminal iteration, so asking is free of side effects — which is why the
  // probe is gated on a reaped status rather than run for every node.
  // Deps are the three primitives, not the `paneSource` object: the detail panel
  // re-renders on every I/O poll tick, so an object identity here would cancel and
  // restart the probe once a second and never land.
  const paneRunId = paneSource?.runId;
  const paneNodeId = paneSource?.nodeId;
  const paneIter = paneSource?.iter;
  useEffect(() => {
    if (mode !== "probing") return;
    if (paneRunId === undefined || paneNodeId === undefined || paneIter === undefined) {
      return;
    }
    let cancelled = false;
    fetchPane(paneRunId, paneNodeId, paneIter)
      .then((pane) => {
        if (cancelled) return;
        if (pane.source === "live" || pane.source === "resumed") {
          setMode("live");
          return;
        }
        setFrozen({
          content: pane.content,
          preserved: pane.source === "snapshot",
        });
        setMode("frozen");
      })
      .catch(() => {
        if (cancelled) return;
        setFrozen({ content: "Pane unavailable.", preserved: false });
        setMode("frozen");
      });
    return () => {
      cancelled = true;
    };
  }, [mode, paneRunId, paneNodeId, paneIter]);

  const reprobe = useCallback(() => setMode((current) => (current === "live" ? "probing" : current)), []);

  return { mode, frozen, reprobe };
}
