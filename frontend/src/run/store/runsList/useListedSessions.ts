import { useCallback, useEffect, useMemo, useState } from "react";
import { keepSame } from "../../../shared/lib/keepSame";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { fetchSessionRuns } from "../../api/runs";
import { SESSIONS_HIDDEN, withSessions, type SessionsShown } from "../../model/listedSessions";
import type { WsMessage } from "../../model/liveStream";
import { useLiveRefresh } from "../useLiveRefresh";

const POLL_MS = 5_000;

function concernsSessions(msg: WsMessage): boolean {
  return (
    msg.type === "event" ||
    msg.type === "run_forgotten" ||
    msg.type === "hosted_session_changed" ||
    msg.type === "hosted_session_forgotten"
  );
}

/**
 * The Runs the list draws: `runs`, and the Runs de session while the filter
 * asks for them. They are read here, not with the Runs of the app: the
 * alerts, the counters and the palette never see them.
 */
export function useListedSessions(runs: RunListEntry[], shown: SessionsShown): RunListEntry[] {
  const asked = shown !== SESSIONS_HIDDEN;
  const [sessions, setSessions] = useState<RunListEntry[]>([]);
  const load = useCallback(() => {
    fetchSessionRuns().then(
      (read) => setSessions((held) => keepSame(held, read, (r) => r.run_id)),
      () => {
        // unreachable: the last list stays, the next refresh asks again
      },
    );
  }, []);
  useEffect(() => {
    if (asked) load();
  }, [asked, load]);
  useLiveRefresh(load, concernsSessions, POLL_MS, asked);
  return useMemo(() => (asked ? withSessions(runs, sessions) : runs), [asked, runs, sessions]);
}
