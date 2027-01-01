import { useCallback, useSyncExternalStore } from "react";
import type { WsMessage } from "../../run/model/liveStream";
import { useDaemonSocket } from "../../run/store/useDaemonSocket";
import type { HostedSession } from "../model/hostedSession";

/**
 * A Session hébergée an earlier version opened has no Run: its relaunch opens
 * one, under the same key and another id. What shows it by its id goes on with
 * the session that took its key, whoever relaunched it, from any Poste.
 */

/** What names a session, as `/ws` and the daemon's answers give it. */
type Named = Partial<Pick<HostedSession, "extension" | "key" | "run_id">> & { id: string };

/** The sessions without a Run read or heard of: their id, by extension and key. */
const formers = new Map<string, string>();
/** The id of the session that took each of them over, by its own. */
const successors = new Map<string, string>();
const listeners = new Set<() => void>();

const ownerOf = ({ extension, key }: Named) => (extension && key ? JSON.stringify([extension, key]) : null);

function succeed(id: string, successor: string | null) {
  if ((successors.get(id) ?? null) === successor) return;
  if (successor === null) successors.delete(id);
  else successors.set(id, successor);
  for (const listener of listeners) listener();
}

/** A session as the daemon answered it. The answer may be older than what
 *  `/ws` said since: it never undoes a takeover. */
export function noteSession(session: Named) {
  const owner = ownerOf(session);
  if (owner && !session.run_id && !successors.has(session.id)) formers.set(owner, session.id);
}

/** The relaunch of `id` answered `session`. */
export function noteRelaunch(id: string, session: Named) {
  if (session.id !== id) succeed(id, session.id);
}

function hear(msg: WsMessage) {
  const owner = msg.session && ownerOf(msg.session);
  if (!msg.session || !owner) return;
  if (msg.type === "hosted_session_forgotten") {
    formers.delete(owner);
  } else if (msg.type === "hosted_session_changed" && !msg.session.run_id) {
    // It stands by itself: also after the Run that took it over did not start.
    formers.set(owner, msg.session.id);
    succeed(msg.session.id, null);
  } else if (msg.type === "hosted_session_changed") {
    const former = formers.get(owner);
    if (former) succeed(former, msg.session.id);
  }
}

/** The id the session `id` goes by now: its own, or that of the session that
 *  took it over. Holds the tab's stream open. */
export function useStandingSession(id: string): string {
  const { subscribe } = useDaemonSocket();
  const watch = useCallback(
    (listener: () => void) => {
      listeners.add(listener);
      const unsubscribe = subscribe(hear);
      return () => {
        listeners.delete(listener);
        unsubscribe();
      };
    },
    [subscribe],
  );
  return useSyncExternalStore(watch, () => successors.get(id) ?? id);
}
