import { useMemo } from "react";
import { useLocationContext } from "./catalogue";
import type { StatsPeriod, StatsTabContext } from "./contract";

/**
 * The context of the `stats/tab` tabs: the period on screen, the Refresh
 * count, and `path` only while the tab a deep link opened is on screen.
 */
export function useStatsTabContext(
  preset: StatsPeriod["preset"],
  period: Omit<StatsPeriod, "preset">,
  refresh: number,
  path: string | undefined,
): StatsTabContext {
  const extra = useMemo(
    () => ({ period: { preset, ...period }, refresh, ...(path === undefined ? {} : { path }) }),
    [preset, period, refresh, path],
  );
  return useLocationContext<StatsTabContext>("stats/tab", extra);
}
