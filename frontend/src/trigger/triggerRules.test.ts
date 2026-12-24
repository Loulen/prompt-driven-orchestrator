import { expect, it } from "vitest";
import { table } from "../test/table";
import * as cron from "./model/cronPresets";
import { formatFireTs, lastOutcomeTooltip, normalizeOutcomeFilter, outcomeTone, outcomeWord, overlapLabel } from "./model/outcome";
import { shouldClearTriggerOnCanvasFocus } from "./model/triggerCanvasReconcile";

/** What the Triggers' pages read before they draw: a schedule in words, a fire in a colour, when the canvas takes the place of a Trigger. */
it("a schedule reads in words, in the zone the daemon reads it in when that changes anything", () => {
  table<string, unknown[]>(
    {
      "every quarter": ["*/15 * * * *", ["every_15_min", "every 15 min", null]],
      hourly: [" 0  * * * * ", ["hourly", "hourly", null]],
      daily: ["5 9 * * *", ["daily", "daily at 09:05 UTC", { hour: 9, minute: 5 }]],
      "daily, spaced out": ["30   18 * * *", ["daily", "daily at 18:30 UTC", { hour: 18, minute: 30 }]],
      "one day a week": ["17 3 * * 1", ["custom", "17 3 * * 1 UTC", null]],
      "the first of the month": ["0 0 1 * *", ["custom", "0 0 1 * * UTC", null]],
      "every five minutes": ["*/5 * * * *", ["custom", "*/5 * * * *", null]],
      "not a schedule": ["every day", ["custom", "every day", null]],
    },
    (text) => [cron.cronToPreset(text), cron.humanizeCron(text), cron.parseDailyTime(text)],
  );
  expect(cron.CRON_PRESETS.map(({ id, label }) => `${label}: ${cron.presetToCron(id)}, ${cron.presetToCron(id, { hour: 18, minute: 30 })}`)).toEqual(["Every 15 min: */15 * * * *, */15 * * * *", "Hourly: 0 * * * *, 0 * * * *", "Daily: 0 9 * * *, 30 18 * * *"]);
});

it("each outcome has its word and its colour; the last one, and the last fire, are told apart (CORE-232)", () => {
  const outcomes = ["fired", "skipped-overlap", "skipped-suspended", "guard-exit-nonzero", "guard-error", "error", "refused", "something new", null];
  expect(outcomes.map((o) => `${o && outcomeWord(o)}: ${outcomeTone(o)}`)).toEqual([
    "Fired: done", "Skipped, overlap: blocked", "Skipped, suspended: blocked", "Guard skip: blocked", "Guard error: blocked", "Error: failed", "Refused: failed", "something new: null", "null: null",
  ]);
  const fired = "2026-11-09T10:25:20.241Z";
  expect([lastOutcomeTooltip({}), lastOutcomeTooltip({ last_fired_at: fired }), lastOutcomeTooltip({ last_outcome: "skipped-overlap", last_fired_at: fired }), lastOutcomeTooltip({ last_outcome: "refused" })]).toEqual([
    "Never fired", "Last fired Nov 9, 10:25 UTC", "Last outcome: Skipped, overlap\nLast fired Nov 9, 10:25 UTC", "Last outcome: Refused\nNever fired",
  ]);
  expect([overlapLabel({ overlap_policy: "skip", max_concurrent: 2 }), overlapLabel({ overlap_policy: "allow" }), overlapLabel({ overlap_policy: "allow", max_concurrent: 1 })]).toEqual(["skip (default)", "allow (unlimited concurrent fires)", "allow (max 1 concurrent)"]);
  expect([null, "fired", { fired: true }, ["refused", "x", "fired", "fired"]].map(normalizeOutcomeFilter)).toEqual([[], [], [], ["fired", "refused"]]);
});

it("a fire is dated in the zone of its schedule, and in the reader's own on demand", () => {
  const zone = process.env.TZ;
  process.env.TZ = "Europe/Paris";
  try {
    expect([formatFireTs("2026-11-01T03:00:00.000Z"), formatFireTs("2026-11-01T03:00:00.000Z", "local"), formatFireTs(undefined), formatFireTs("")]).toEqual(["Nov 1, 03:00 UTC", "Nov 1, 04:00 GMT+1", null, null]);
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

it("the canvas takes the place of a Trigger once someone acts on it, not when the Trigger opens its own Pipeline (#320)", () => {
  const own = { selectedTriggerId: "t1", editActiveTabId: "ship", selectionKind: "none", triggerOpenedTabId: "ship" };
  table<Partial<typeof own> | { triggerOpenedTabId: null } | { selectedTriggerId: null }, boolean>(
    {
      "its own Pipeline opens": [{}, false],
      "a node is chosen": [{ selectionKind: "node" }, true],
      "an edge": [{ selectionKind: "edge" }, true],
      "another tab": [{ editActiveTabId: "other" }, true],
      "a Pipeline it did not open": [{ triggerOpenedTabId: null }, true],
      "no Trigger chosen": [{ selectedTriggerId: null, editActiveTabId: "other", selectionKind: "node" } as never, false],
    },
    (over) => shouldClearTriggerOnCanvasFocus({ ...own, ...over }),
  );
});
