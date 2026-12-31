import type { StatsCostAggregate } from "../shared/generated/StatsCostAggregate";
import type { StatsSessionsCost } from "../shared/generated/StatsSessionsCost";

/** A cost with nothing in it. */
export const NOTHING_SPENT: StatsCostAggregate = {
  usd: null,
  average_usd: null,
  median_usd: null,
  estimated: true,
  partial: false,
  executions: 0,
  readable: 0,
  unknown: 0,
  unpriced_models: [],
  missing_reasons: [],
  harnesses: [],
};

/** No session outside pipelines in the period. */
export const NO_SESSIONS_COST: StatsSessionsCost = { total: NOTHING_SPENT, by_opener: [] };
