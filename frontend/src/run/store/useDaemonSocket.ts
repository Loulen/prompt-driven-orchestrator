import { useEffect, useSyncExternalStore } from "react";
import { openProbedSocket, type ProbedSocket, type ProbedSocketState } from "../../shared/http/probedSocket";
import type { WsMessage } from "../model/liveStream";
import { waitingAlertsOn } from "./waitingAlertSettings";

export type ConnectionStatus = "connected" | "reconnecting" | "disconnected";

/** The `performance` mark of each opening of the event stream. */
export const STREAM_OPEN_MARK = "ws:ouvert";

/** The stream's delay of silence (ADR-0083 §5): the daemon beats `/ws` every
 *  5 s, so three missed beats make a dead socket, closed and probed again. */
export const STREAM_SILENCE_MS = 15_000;

/** This tab's identity on the event stream (API 0.23), drawn once per page
 *  load: each reopening of `/ws` names it, so the daemon replaces the tab's
 *  previous connection (a proxy may keep it half-open) and its Presence falls
 *  at once. Not kept in `sessionStorage`: a duplicated tab would copy it, and
 *  the two tabs would replace each other. */
export const STREAM_TAB: string = newTabId();

/** A random tab identity. `crypto.randomUUID` exists only in a secure
 *  context: a page served over plain HTTP from another host than localhost
 *  falls back on the clock and `Math.random`. */
export function newTabId(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === "function") return c.randomUUID();
  const random = Math.floor(Math.random() * 36 ** 8).toString(36);
  return `tab-${Date.now().toString(36)}-${random}`;
}

/** The signal to re-read everything (ADR-0083 §6): nothing missed while away
 *  is replayed, so a full re-read is the only way back to the real state. */
export const RESYNC: WsMessage = { type: "resync" };

/** Which messages the stream hands its subscribers. A table over every type
 *  of {@link WsMessage}, so a new type does not compile until it is decided
 *  here: a type left out of a plain allowlist was silently dropped before it
 *  reached the App dispatcher (#348, CORE-543). */
const RELAYED: Readonly<Record<WsMessage["type"], boolean>> = {
  // The greeting and the beat stay in the stream: the beat only proves it alive.
  ready: false,
  heartbeat: false,
  event: true,
  pipeline_changed: true,
  trigger_created: true,
  trigger_fired: true,
  // A Trigger edited elsewhere, or all of them when an extension signals that
  // their suspensions changed (no `trigger_id`): the list reads them again.
  trigger_updated: true,
  trigger_deleted: true,
  // #348: the global pause, so a second client's banner lights up.
  triggers_paused: true,
  // #552: a Projet created, renamed or deleted elsewhere.
  project_changed: true,
  // A harness's model catalogue probed again (« Refresh models »).
  harness_catalogue_changed: true,
  // An extension installed, removed, failed or restarted while the daemon runs.
  extensions_changed: true,
  // The instance settings written elsewhere (`pdo settings set`, another browser).
  instance_settings_changed: true,
  // A provider of Runners says their Capacité changed: the status bar's gauge
  // reads `GET /sessions` again.
  runner_capacity_changed: true,
  // The validation of a Pipeline changed (CONTEXT.md « Pipeline validé »).
  pipeline_validation_changed: true,
  // ADR-0088: who has a Pipeline's shared draft open, and its changes.
  pipeline_draft_changed: true,
  // ADR-0088: a Save numbered a new version of a Pipeline.
  pipeline_version_changed: true,
  // No subscriber reads these two.
  cost_prices_synced: false,
  run_forgotten: false,
  // API 0.12: who has which Run open.
  presence_arrived: true,
  presence_left: true,
  // API 0.19: a Session hébergée changed (its terminal's zoom follows it), was
  // forgotten, or its Artefacts live changed: its detail follows them.
  hosted_session_changed: true,
  hosted_session_forgotten: true,
  hosted_live_artifacts_changed: true,
  // An extension's own event: the counter of its Page re-reads on it.
  extension_event: true,
  // The caller's support agent: « Still there? », an answer, its end.
  support_agent_changed: true,
  // ADR-0083 §6: the daemon lost messages for this client.
  resync: true,
};

/**
 * The tab's one event stream (`/ws`), shared by everything that listens to
 * it: the App, the Review page (ADR-0083: one stream per tab). Opened, through
 * the probe, by the first user and closed with the last; a socket silent for
 * {@link STREAM_SILENCE_MS} is closed and probed again.
 *
 * Its listeners get {@link RESYNC} after each (re)opening, on a return to the
 * tab, on a return of the network, and when the daemon sends it: they re-read
 * their whole state then.
 */
const listeners = new Set<(msg: WsMessage) => void>();
const statusListeners = new Set<() => void>();
let stream: ProbedSocket | null = null;
let users = 0;
let status: ConnectionStatus = "disconnected";
/** The Run this tab shows (API 0.12), told to the daemon at each opening. */
let shownRun: string | null = null;

function statusOf(state: ProbedSocketState): ConnectionStatus {
  switch (state) {
    case "ouvert":
      return "connected";
    case "hors_ligne":
      return "reconnecting";
    case "connexion":
      return "disconnected";
  }
}

function setStatus(next: ConnectionStatus) {
  status = next;
  for (const listener of statusListeners) listener();
}

function emit(msg: WsMessage) {
  for (const listener of listeners) listener(msg);
}

/** Back on the tab, or back online: an open stream re-reads at once (a
 *  silent one was just dropped by the probe, and its reopening re-reads). */
function wake() {
  if (document.visibilityState === "hidden" || status !== "connected") return;
  emit(RESYNC);
}

function acquire() {
  users += 1;
  if (stream) return;
  const socket = openProbedSocket(`/ws?tab=${STREAM_TAB}`, {
    silenceMs: STREAM_SILENCE_MS,
    // A hidden tab keeps its stream coming back while the waiting alerts are on.
    whileHidden: waitingAlertsOn,
  });
  stream = socket;
  socket.onState((state) => {
    if (state === "ouvert") performance.mark?.(STREAM_OPEN_MARK);
    setStatus(statusOf(state));
    if (state === "ouvert") {
      if (shownRun) tellShownRun();
      emit(RESYNC);
    }
  });
  socket.onMessage((data) => {
    if (typeof data !== "string") return;
    let msg: WsMessage;
    try {
      msg = JSON.parse(data);
    } catch {
      return; // ignore malformed messages
    }
    if (!Object.hasOwn(RELAYED, msg.type) || !RELAYED[msg.type]) return;
    emit(msg);
  });
  document.addEventListener("visibilitychange", wake);
  window.addEventListener("online", wake);
}

function release() {
  users -= 1;
  if (users > 0 || !stream) return;
  stream.close();
  stream = null;
  document.removeEventListener("visibilitychange", wake);
  window.removeEventListener("online", wake);
  setStatus("disconnected");
}

function tellShownRun() {
  stream?.send(JSON.stringify({ type: "show_run", run_id: shownRun }));
}

/**
 * Tell the daemon which Run this tab shows, or `null` for none (API 0.12): the
 * Presences on the Runs. Said again at each (re)opening of the stream; the
 * stream's end is the tab's departure.
 */
export function showRun(runId: string | null) {
  if (runId === shownRun) return;
  shownRun = runId;
  tellShownRun();
}

/** Listen to the stream's messages; returns the unsubscribe. */
export function subscribe(listener: (msg: WsMessage) => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function watchStatus(listener: () => void) {
  statusListeners.add(listener);
  return () => {
    statusListeners.delete(listener);
  };
}

/** The stream's status, without opening it: for a view inside the App, which
 *  holds the stream. */
export function useDaemonStreamStatus(): ConnectionStatus {
  return useSyncExternalStore(watchStatus, () => status);
}

/** The tab's event stream: its status and its subscription. Every caller
 *  shares one socket. */
export function useDaemonSocket() {
  const current = useSyncExternalStore(watchStatus, () => status);
  useEffect(() => {
    acquire();
    return release;
  }, []);
  return { status: current, subscribe };
}
