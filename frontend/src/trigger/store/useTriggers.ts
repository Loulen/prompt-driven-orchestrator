import { useCallback, useState } from "react";
import type { TriggerListEntry } from "../../shared/generated/TriggerListEntry";
import { keepSame } from "../../shared/lib/keepSame";
import { fetchTriggers } from "../api/triggers";

/** The Triggers list, refreshed on demand (mount, and every `trigger_*` WS push). */
export function useTriggers() {
  const [triggers, setTriggers] = useState<TriggerListEntry[]>([]);

  const refresh = useCallback(async () => {
    try {
      const read = await fetchTriggers();
      setTriggers((held) => keepSame(held, read, (t) => t.id));
    } catch {
      // ignore
    }
  }, []);

  return { triggers, refresh };
}
