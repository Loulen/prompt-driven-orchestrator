// Interrupt (CONTEXT.md « Mode Chat », CORE-462): stop what the agent is doing
// without ending the node. It is the Escape key of the node's terminal, sent
// through the PTY socket that already exists (`WS /sessions/<session>/pty`):
// no daemon contract of its own. The socket is opened for the keystroke only.
// As with the terminal of the Mode Canvas, a connection that is the first to
// drive the session counts as taking control of it (`NodeTakenOver`).

import { openProbedSocket } from "../../shared/http/probedSocket";
import { posteId } from "../model/poste";
import { isWatching, parseRoleFrame, READ_ONLY_HINT, readOnlyOf, SOLO, type TerminalRole } from "../model/terminalRole";

/** The key the harnesses read as « stop the current turn ». */
export const ESCAPE_KEY = new Uint8Array([0x1b]);

/** How long the daemon has to tell this connection it only watches. */
const ROLE_GRACE_MS = 400;
/** How long the socket has to open. */
const OPEN_TIMEOUT_MS = 5_000;
/** Time for the keystroke to leave before the socket closes. */
const FLUSH_MS = 100;

export type InterruptOutcome =
  | { kind: "sent" }
  /** The terminal is another browser's (or read-only): the key was not sent. */
  | { kind: "refused"; message: string }
  | { kind: "failed"; message: string };

/** The session of a node's iteration, named as the daemon names it. */
function nodeSession(runId: string, nodeId: string, iter: number): string {
  return `pdo-${runId}-${nodeId}-iter-${iter}`;
}

/** Press Escape in the session of `(run, node, iter)`. */
export function interruptNode(runId: string, nodeId: string, iter: number): Promise<InterruptOutcome> {
  const path = `/sessions/${encodeURIComponent(nodeSession(runId, nodeId, iter))}/pty?poste=${encodeURIComponent(posteId())}`;
  return new Promise((resolve) => {
    const socket = openProbedSocket(path, { reconnect: false });
    let role: TerminalRole = SOLO;
    let settled = false;
    const finish = (outcome: InterruptOutcome) => {
      if (settled) return;
      settled = true;
      clearTimeout(openTimer);
      socket.close();
      resolve(outcome);
    };
    const openTimer = setTimeout(
      () => finish({ kind: "failed", message: "The terminal did not answer: the agent was not interrupted" }),
      OPEN_TIMEOUT_MS,
    );
    socket.onMessage((data) => {
      if (typeof data !== "string") return;
      const next = parseRoleFrame(data);
      if (next) role = next;
    });
    socket.onState((state) => {
      if (state === "hors_ligne") {
        finish({ kind: "failed", message: "The terminal is not reachable: the agent was not interrupted" });
        return;
      }
      if (state !== "ouvert" || settled) return;
      clearTimeout(openTimer);
      setTimeout(() => {
        if (settled) return;
        if (isWatching(role)) {
          finish({ kind: "refused", message: readOnlyOf(role) ?? READ_ONLY_HINT });
          return;
        }
        if (!socket.send(ESCAPE_KEY)) {
          finish({ kind: "failed", message: "The terminal closed: the agent was not interrupted" });
          return;
        }
        setTimeout(() => finish({ kind: "sent" }), FLUSH_MS);
      }, ROLE_GRACE_MS);
    });
  });
}
