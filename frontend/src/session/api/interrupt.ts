// Interrupt (CONTEXT.md « Mode Chat », CORE-462): stop what the agent is doing
// without ending the node. It is the Escape key of the node's terminal, which
// the daemon presses itself on an `interrupt` frame of the PTY socket
// (`WS /sessions/<session>/pty`): an Escape byte sent down the socket would only
// leave the scroll of a scrolled-up terminal, and tmux would drop it if the
// socket closed before its `escape-time` (CORE-693). The socket is opened for
// the request only, and closed on its answer.
// As with the terminal of the Mode Canvas, a connection that is the first to
// drive the session counts as taking control of it (`NodeTakenOver`).

import { openProbedSocket } from "../../shared/http/probedSocket";
import { posteId } from "../model/poste";
import { isWatching, parseRoleFrame, READ_ONLY_HINT, readOnlyOf, SOLO, type TerminalRole } from "../model/terminalRole";

/** The client -> daemon frame that asks to interrupt the agent. */
export const INTERRUPT_FRAME = JSON.stringify({ type: "interrupt" });

/** How long the socket has to open. */
const OPEN_TIMEOUT_MS = 5_000;
/** How long the daemon has to answer: a little over the 10 s it gives a Runner
 *  on another machine. */
const ANSWER_TIMEOUT_MS = 12_000;

export type InterruptOutcome =
  | { kind: "sent" }
  /** The terminal is another browser's (or read-only): the key was not sent. */
  | { kind: "refused"; message: string }
  | { kind: "failed"; message: string };

/** Whether the key was pressed, from the daemon's `interrupted` frame; `null`
 *  for any other frame. */
function parseAnswer(text: string): boolean | null {
  try {
    const msg = JSON.parse(text) as { type?: unknown; sent?: unknown } | null;
    return msg?.type === "interrupted" ? msg.sent === true : null;
  } catch {
    return null;
  }
}

/** The session of a node's iteration, named as the daemon names it. */
function nodeSession(runId: string, nodeId: string, iter: number): string {
  return `pdo-${runId}-${nodeId}-iter-${iter}`;
}

/** Interrupt the agent in the session of `(run, node, iter)`. */
export function interruptNode(runId: string, nodeId: string, iter: number): Promise<InterruptOutcome> {
  const path = `/sessions/${encodeURIComponent(nodeSession(runId, nodeId, iter))}/pty?poste=${encodeURIComponent(posteId())}`;
  return new Promise((resolve) => {
    const socket = openProbedSocket(path, { reconnect: false });
    let role: TerminalRole = SOLO;
    let asked = false;
    let settled = false;
    const finish = (outcome: InterruptOutcome) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.close();
      resolve(outcome);
    };
    let timer = setTimeout(
      () => finish({ kind: "failed", message: "The terminal did not answer: the agent was not interrupted" }),
      OPEN_TIMEOUT_MS,
    );
    socket.onMessage((data) => {
      if (typeof data !== "string") return;
      // The role comes before the answer: the daemon sends it as we connect.
      role = parseRoleFrame(data) ?? role;
      const sent = parseAnswer(data);
      if (sent === null) return;
      if (sent) finish({ kind: "sent" });
      else if (isWatching(role)) finish({ kind: "refused", message: readOnlyOf(role) ?? READ_ONLY_HINT });
      else finish({ kind: "failed", message: "The agent's terminal refused the key: the agent was not interrupted" });
    });
    socket.onState((state) => {
      if (settled) return;
      if (state === "hors_ligne") {
        const message = asked
          ? "The terminal closed before answering: the agent may not have been interrupted"
          : "The terminal is not reachable: the agent was not interrupted";
        finish({ kind: "failed", message });
        return;
      }
      if (state !== "ouvert") return;
      if (!socket.send(INTERRUPT_FRAME)) {
        finish({ kind: "failed", message: "The terminal closed: the agent was not interrupted" });
        return;
      }
      asked = true;
      clearTimeout(timer);
      timer = setTimeout(
        () => finish({ kind: "failed", message: "The terminal did not answer: the agent may not have been interrupted" }),
        ANSWER_TIMEOUT_MS,
      );
    });
  });
}
