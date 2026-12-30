// The session context's routes: the status bar's gauges, a node's pane, the
// OS terminal pop-outs, the run shell, a text written into a node's input and
// the Zoom du terminal, the answer to a native question. The terminal itself is the
// `WS /sessions/<session>/pty` bridge (see `components/TmuxTerminal`).

import type { DaemonStatus } from "../../platform/model/daemon";
import type { NativeAnswerRequest } from "../../shared/generated/NativeAnswerRequest";
import type { NativeAnswerResponse } from "../../shared/generated/NativeAnswerResponse";
import type { ReplyResponse } from "../../shared/generated/ReplyResponse";
import type { ShellResponse } from "../../shared/generated/ShellResponse";
import type { TakeInputResponse } from "../../shared/generated/TakeInputResponse";
import type { WriteInputResponse } from "../../shared/generated/WriteInputResponse";
import type { TerminalTextResponse } from "../../shared/generated/TerminalTextResponse";
import type { TerminalZoomResponse } from "../../shared/generated/TerminalZoomResponse";
import { request } from "../../shared/http/client";
import { posteId } from "../model/poste";

export function fetchSessions(): Promise<DaemonStatus> {
  return request<DaemonStatus>("GET", "/sessions");
}

export function attachSession(sessionId: string): Promise<void> {
  return request<void>(
    "POST",
    `/sessions/${encodeURIComponent(sessionId)}/attach`,
    { responseMode: "void", label: "attach", silent: true },
  );
}

/** How this browser may open the terminal of a session (its PTY access). */
export type PtyAccess =
  | { access: "drives" }
  | { access: "read_only"; sentence: string };

/**
 * Ask, in HTTP, how this browser may open the terminal of `sessionId`: the
 * refusal of its PTY upgrade (`403` with the Phrase de refus, `404` when
 * concealed) is thrown as an `ApiError`. A browser cannot read the refusal of
 * a WebSocket upgrade: this says why the terminal stays empty.
 */
export function fetchPtyAccess(sessionId: string): Promise<PtyAccess> {
  return request<PtyAccess>(
    "GET",
    `/sessions/${encodeURIComponent(sessionId)}/pty/access`,
    { label: "terminal access" },
  );
}

export function attachManager(runId: string): Promise<void> {
  return request<void>(
    "POST",
    `/sessions/${encodeURIComponent(runId)}/manager/attach`,
    { responseMode: "void", label: "manager attach", silent: true },
  );
}

/**
 * Open (or re-attach) an ad-hoc bash shell in a terminal run's pipeline
 * worktree (#316 / ADR-0021). Create-if-absent; returns the tmux session name to
 * attach to via the existing `WS /sessions/<session>/pty` bridge (no OS spawn).
 * `created` distinguishes a fresh shell from a re-attach; `place` says where it runs.
 */
export function openRunShell(runId: string): Promise<ShellResponse> {
  return request<ShellResponse>(
    "POST",
    `/sessions/${encodeURIComponent(runId)}/shell`,
    { label: "Opening shell" },
  );
}

export interface PaneResponse {
  content: string;
  session_name: string;
  resumed: boolean;
  stale: boolean;
  /**
   * Provenance of `content` (#205): "live" (captured from a running session),
   * "resumed" (a dead latest-iter session was re-attached), "snapshot" (the
   * persisted post-mortem pane of a reaped terminal node), or "unavailable"
   * (no session and no snapshot).
   */
  source: "live" | "resumed" | "snapshot" | "unavailable";
}

export function fetchPane(
  runId: string,
  nodeId: string,
  iter: number,
): Promise<PaneResponse> {
  return request<PaneResponse>(
    "GET",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/pane`,
    { query: { iter }, label: "GET pane" },
  );
}

/** Write `text` into the input of a node's live session **without** pressing
 *  Enter: the user completes and submits it in the terminal. The request names
 *  this browser's poste: the daemon refuses it (`409 not_pilot`) while another
 *  poste pilots the terminal (ADR-0075). */
export function sendTextToNodeTerminal(
  runId: string,
  nodeId: string,
  iter: number,
  text: string,
): Promise<TerminalTextResponse> {
  return request<TerminalTextResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/terminal-text`,
    { body: { iter, text, poste: posteId() }, label: "Sending to terminal" },
  );
}

/** Answer the native question waiting in a node's session (CORE-366): the
 *  daemon types the keys that pick the options in its dialog. A refusal
 *  (`409 already_answered`, `not_held`…) is the caller's to say. */
export function answerNativeQuestion(
  runId: string,
  nodeId: string,
  body: NativeAnswerRequest,
): Promise<NativeAnswerResponse> {
  return request<NativeAnswerResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/native-question/answer`,
    { body, label: "Answering the question" },
  );
}

/** The Réponse (CORE-365): `text` pasted **and submitted** into the session of
 *  a node's iteration, as the user's message — during a wait (which it lifts)
 *  or the agent's turn (queued). A spectator may send it: it takes no control,
 *  and the answer says whether another poste keeps the terminal. A refusal
 *  (`4xx`) is the caller's to say, at the gesture. */
export function replyToNode(runId: string, nodeId: string, iter: number, text: string): Promise<ReplyResponse> {
  return request<ReplyResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/reply`,
    { body: { iter, text, poste: posteId() }, label: "Sending the reply", quietOn: [400, 403, 404, 409] },
  );
}

/**
 * Empty the agent's input of a node, then type `text` into it, without Enter
 * (CORE-488): the Brouillon follows the person into the terminal. Refused by
 * name when another poste drives the terminal (`not_pilot`), when the harness
 * has no Profil de saisie (`input_not_supported`) or shows no input box.
 */
export function writeAgentInput(runId: string, nodeId: string, iter: number, text: string): Promise<WriteInputResponse> {
  return request<WriteInputResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/input`,
    { body: { iter, text, poste: posteId() }, label: "Writing the draft into the terminal", silent: true },
  );
}

/** Read what the agent's input of a node holds, then empty it (CORE-488): back to the Brouillon. */
export function takeAgentInput(runId: string, nodeId: string, iter: number): Promise<TakeInputResponse> {
  return request<TakeInputResponse>(
    "POST",
    `/runs/${encodeURIComponent(runId)}/nodes/${encodeURIComponent(nodeId)}/input/take`,
    { body: { iter, poste: posteId() }, label: "Reading the terminal's input", silent: true },
  );
}

/** The Zoom du terminal of a session (CORE-124): `hosted` says whether the
 *  session carries one (a Session hébergée); any other is at 100 %. */
export function fetchTerminalZoom(session: string): Promise<TerminalZoomResponse> {
  return request<TerminalZoomResponse>(
    "GET",
    `/sessions/${encodeURIComponent(session)}/terminal-zoom`,
    { label: "terminal zoom" },
  );
}

/** Set the Zoom du terminal of a Session hébergée, for every Poste on it. */
export function putTerminalZoom(session: string, zoom: number): Promise<TerminalZoomResponse> {
  return request<TerminalZoomResponse>(
    "PUT",
    `/sessions/${encodeURIComponent(session)}/terminal-zoom`,
    { body: { zoom }, label: "Terminal zoom", silent: true },
  );
}
