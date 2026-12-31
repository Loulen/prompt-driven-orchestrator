import { useEffect, useState } from "react";
import { useDaemonSocket } from "../../run/store/useDaemonSocket";
import { fetchHostedSession } from "../api/hostedSessions";
import type { HostedState } from "../model/hostedSession";
import type { Unattached } from "../model/terminalPane";

/** What a terminal knows of the process of its session. */
interface Launch {
  session: string;
  /** `null` until the daemon answered; `unread`: it could not say. */
  state: HostedState | "unread" | null;
  /** How many times it came up after it was not. */
  count: number;
}

const isUp = (state: Launch["state"]) => state === "running" || state === "awaiting_user";
const isDown = (state: Launch["state"]) => state === "starting" || state === "ended";

function after(known: Launch, session: string, state: Launch["state"]): Launch {
  if (known.session !== session) return { session, state, count: 0 };
  return { session, state, count: known.count + (isDown(known.state) && isUp(state) ? 1 : 0) };
}

/**
 * Whether the terminal of the Session hébergée `session` may connect, read
 * from the daemon then followed on `/ws`: while it is `starting` it has no
 * terminal to open, and a connection made then ends for good. From `running`
 * on, the daemon holds the connection until the terminal exists. `count` goes
 * up each time it comes up (CORE-125): its terminal connects anew instead of
 * staying on the closed one.
 *
 * `hosted` false: another session, always to connect to. So is one whose state
 * cannot be read.
 */
export function useSessionLaunch(session: string, hosted: boolean): { unattached?: Unattached; count: number } {
  const { subscribe } = useDaemonSocket();
  const [known, setKnown] = useState<Launch>({ session, state: null, count: 0 });

  useEffect(() => {
    if (!hosted) return;
    // The last thing asked or heard: an answer older than it says nothing.
    let latest = 0;
    const hear = (state: HostedState) => setKnown((current) => after(current, session, state));
    const read = () => {
      const asked = ++latest;
      fetchHostedSession(session).then(
        ({ state }) => {
          if (asked === latest) hear(state);
        },
        () => {
          if (asked !== latest) return;
          setKnown((current) =>
            current.session === session && current.state !== null ? current : { session, state: "unread", count: 0 },
          );
        },
      );
    };
    const unsubscribe = subscribe((msg) => {
      if (msg.type === "resync") read();
      if (msg.type === "hosted_session_changed" && msg.session?.id === session && msg.session.state) {
        latest += 1;
        hear(msg.session.state);
      }
    });
    read();
    return () => {
      latest = -1;
      unsubscribe();
    };
  }, [session, hosted, subscribe]);

  if (!hosted) return { count: 0 };
  const { state, count } = known.session === session ? known : { state: null, count: 0 };
  if (state === null) return { unattached: "probing", count };
  return { unattached: state === "starting" ? "starting" : undefined, count };
}
