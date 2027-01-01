import { useCallback, useSyncExternalStore } from "react";
import type { WsMessage } from "../../run/model/liveStream";
import { subscribe, useDaemonSocket } from "../../run/store/useDaemonSocket";
import { fetchHostedSessionByKey } from "../api/hostedSessions";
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
/** What shows a session, by its listener: the id it was given. */
const shown = new Map<() => void, string>();
/** The last question to the daemon about each extension and key, until it is
 *  answered or `/ws` says something newer. */
const asked = new Map<string, symbol>();
let unsubscribe = () => {};

const ownerOf = ({ extension, key }: Named) => (extension && key ? JSON.stringify([extension, key]) : null);

function succeed(id: string, successor: string | null) {
  if ((successors.get(id) ?? null) === successor) return;
  if (successor === null) successors.delete(id);
  else successors.set(id, successor);
  for (const listener of shown.keys()) listener();
}

/** A session as the daemon answered it. The answer may be older than what
 *  `/ws` said since: it never undoes a takeover. */
export function noteSession(session: Named) {
  const owner = ownerOf(session);
  if (owner && !session.run_id && !successors.has(session.id)) formers.set(owner, session.id);
}

/** The relaunch of `id` answered `session`. */
export function noteRelaunch(id: string, session: Named) {
  const owner = ownerOf(session);
  if (owner) asked.delete(owner);
  if (session.id !== id) succeed(id, session.id);
}

/** Ask the daemon which session has the key of `former` now: what `/ws` said
 *  while nothing listened is not said again. */
function seek(owner: string, former: string) {
  const question = Symbol();
  asked.set(owner, question);
  const [extension, key] = JSON.parse(owner) as [string, string];
  fetchHostedSessionByKey(extension, key).then(
    (session) => {
      if (asked.get(owner) !== question) return;
      asked.delete(owner);
      succeed(former, session.id === former ? null : session.id);
    },
    // None the caller may read, or the daemon away: the next resync asks again.
    () => undefined,
  );
}

function hear(msg: WsMessage) {
  if (msg.type === "resync") {
    const ids = new Set(shown.values());
    for (const [owner, former] of formers) if (ids.has(former)) seek(owner, former);
    return;
  }
  const owner = msg.session && ownerOf(msg.session);
  if (!msg.session || !owner) return;
  asked.delete(owner);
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

/** Every reader shares one subscription: the stream counts a listener once, so
 *  the first reader gone would take `hear` from the others. */
function watch(id: string, listener: () => void) {
  if (shown.size === 0) unsubscribe = subscribe(hear);
  const first = ![...shown.values()].includes(id);
  shown.set(listener, id);
  if (first) for (const [owner, former] of formers) if (former === id) seek(owner, former);
  return () => {
    shown.delete(listener);
    if (shown.size === 0) unsubscribe();
  };
}

/** The id the session `id` goes by now: its own, or that of the session that
 *  took it over. Holds the tab's stream open. */
export function useStandingSession(id: string): string {
  useDaemonSocket();
  const watching = useCallback((listener: () => void) => watch(id, listener), [id]);
  return useSyncExternalStore(watching, () => successors.get(id) ?? id);
}
