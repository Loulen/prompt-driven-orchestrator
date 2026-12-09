import { useEffect, useState } from "react";
import type { TriggerFire } from "../../shared/generated/TriggerFire";
import { fetchTriggerFires } from "../api/triggers";

interface Loaded {
  triggerId: string;
  filter: string;
  fires: TriggerFire[];
}

/**
 * A Trigger's fire history restricted to `outcomes` (none: every outcome),
 * refetched when the Trigger or the filter changes, or the parent bumps
 * `refreshKey` (every `trigger_fired` WS message, #341).
 *
 * `loading` holds only until the Trigger's first answer; afterwards a new
 * filter keeps the previous rows, `stale` until the daemon answers.
 */
export function useTriggerFires(triggerId: string, outcomes: readonly string[] = [], refreshKey?: number) {
  const filter = outcomes.join(",");
  const [loaded, setLoaded] = useState<Loaded | null>(null);

  useEffect(() => {
    let cancelled = false;
    const answer = (fires: TriggerFire[]) => {
      if (!cancelled) setLoaded({ triggerId, filter, fires });
    };
    fetchTriggerFires(triggerId, filter ? filter.split(",") : [])
      .then(answer)
      .catch(() => answer([]));
    return () => {
      cancelled = true;
    };
  }, [triggerId, filter, refreshKey]);

  const current = loaded?.triggerId === triggerId ? loaded : null;
  return {
    fires: current?.fires ?? [],
    loading: current == null,
    stale: current != null && current.filter !== filter,
  };
}
