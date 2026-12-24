// ADR-0083 §5 — the connection of a live terminal: its delay of silence, the
// daemon's beat on its socket, and the veil over a terminal whose connection
// fell.

import type { PaneMode } from "./terminalPane";

/** The veil over a live terminal whose socket fell. */
export const CONNECTION_CLOSED_LABEL = "Terminal connection closed";
export const RECONNECT_LABEL = "Reconnect";

/**
 * The daemon beats every terminal socket every 10 s. Three missed beats and
 * the socket is dead, even though the browser never saw it close: a half-open
 * connection (laptop asleep, Wi-Fi gone behind a proxy) fires no `close`, and
 * would leave a frozen pane badged « attached · live ».
 */
export const TERMINAL_SILENCE_MS = 30_000;

/**
 * How long a fallen connection waits before the veil comes up. A node that
 * finishes ends its session, and the daemon closes the socket before the
 * node's new status reaches the browser: without this grace, the veil would
 * flash over every node that settles under the user's eyes.
 */
export const VEIL_GRACE_MS = 2_000;

/** Whether a Text frame is the daemon's `{"type":"heartbeat"}` beat: it only
 *  feeds the delay of silence and is never written to the pane. */
export function isHeartbeatFrame(text: string): boolean {
  try {
    const msg: unknown = JSON.parse(text);
    return typeof msg === "object" && msg !== null && (msg as { type?: unknown }).type === "heartbeat";
  } catch {
    return false;
  }
}

/** Whether a live terminal is veiled: its socket was open and fell (closed,
 *  offline or silent), and the node did not settle — a settled node's session
 *  ends on purpose, which is no fault to veil. */
export function isVeiled(mode: PaneMode, dropped: boolean, settled: boolean): boolean {
  return mode === "live" && dropped && !settled;
}

/** The statuses of a node whose session is up. */
const LIVE_STATUSES = new Set(["running", "awaiting_user"]);

/** What the terminal knows of its node's session at one moment: its status,
 *  and when it started (the shown iteration's `started_at`, if known). */
export interface SessionMark {
  status: string | undefined;
  startedAt?: string | null;
}

/** Whether a node of this status holds its session up. */
export const isLive = (status: string | undefined): boolean => status !== undefined && LIVE_STATUSES.has(status);

/**
 * Whether the node's session came back under the same session name, so the
 * terminal whose socket fell with the old one reconnects by itself:
 * - its status turned live from one known and not live (a restart or a
 *   recovery of an `interrupted` node, a retry of a `failed` one; it stayed on
 *   « Terminal connection closed » until Reconnect, FP of CORE-227);
 * - or it stayed live and its start changed (a restart in place of a live
 *   session, Restart clean: the status never leaves `running`, CORE-653).
 *
 * `running` ⇄ `awaiting_user` with the same start is the same session; so is a
 * Runner back, which keeps `started_at`. An unknown start proves nothing.
 */
export function sessionCameBack(previous: SessionMark, next: SessionMark): boolean {
  if (!isLive(next.status) || previous.status === undefined) return false;
  if (!isLive(previous.status)) return true;
  return previous.startedAt != null && next.startedAt != null && previous.startedAt !== next.startedAt;
}
