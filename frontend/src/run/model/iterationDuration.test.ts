import { describe, it, expect } from "vitest";
import {
  displayedDurations,
  iterationDurations,
  iterationIsLive,
  iterationTotalMs,
  lapNeverStarted,
  nodeIterationTimings,
} from "./iterationDuration";

const START = "2026-01-01T00:00:00Z";
const NOW = Date.parse("2026-01-01T00:05:00Z");

describe("iterationTotalMs", () => {
  it("measures a finished iteration from start to end, ignoring now", () => {
    expect(
      iterationTotalMs(
        { status: "completed", started_at: START, completed_at: "2026-01-01T00:12:04Z" },
        NOW,
      ),
    ).toBe(724_000);
  });

  it.each(["running", "awaiting_user"] as const)("runs up to now while %s", (status) => {
    expect(iterationTotalMs({ status, started_at: START, completed_at: null }, NOW)).toBe(
      300_000,
    );
  });

  it("has no duration without a start", () => {
    expect(iterationTotalMs({ status: "skipped", started_at: null, completed_at: null }, NOW)).toBeNull();
  });

  it("has no duration for a stopped iteration without a readable end", () => {
    expect(
      iterationTotalMs({ status: "interrupted", started_at: START, completed_at: null }, NOW),
    ).toBeNull();
    expect(
      iterationTotalMs({ status: "completed", started_at: START, completed_at: "garbage" }, NOW),
    ).toBeNull();
  });

  it("never goes negative on clock skew", () => {
    expect(
      iterationTotalMs({ status: "running", started_at: START, completed_at: null }, NOW - 600_000),
    ).toBe(0);
  });

  it("only running and awaiting iterations are live", () => {
    expect(iterationIsLive("running")).toBe(true);
    expect(iterationIsLive("awaiting_user")).toBe(true);
    expect(iterationIsLive("completed")).toBe(false);
    expect(iterationIsLive("pending")).toBe(false);
  });
});

describe("iterationDurations", () => {
  it("splits a finished iteration into Active and its closed waits", () => {
    expect(
      iterationDurations(
        {
          status: "completed",
          started_at: START,
          completed_at: "2026-01-01T00:12:04Z",
          waited_ms: 213_000,
        },
        NOW,
      ),
    ).toEqual({ total: 724_000, active: 511_000, waiting: 213_000 });
  });

  it("adds the open wait to Waiting, so Active stays put while Total grows", () => {
    const timing = {
      status: "awaiting_user" as const,
      started_at: START,
      completed_at: null,
      waited_ms: 60_000,
      open_wait_since: "2026-01-01T00:04:00Z",
    };
    const at5 = iterationDurations(timing, NOW);
    const at7 = iterationDurations(timing, NOW + 120_000);
    expect(at5).toEqual({ total: 300_000, active: 180_000, waiting: 120_000 });
    expect(at7).toEqual({ total: 420_000, active: 180_000, waiting: 240_000 });
  });

  it("treats an absent waited_ms (older daemon) as no wait", () => {
    expect(
      iterationDurations({ status: "running", started_at: START, completed_at: null }, NOW),
    ).toEqual({ total: 300_000, active: 300_000, waiting: 0 });
  });

  it("caps Waiting at Total so Total = Active + Waiting even on a clock skew", () => {
    const d = iterationDurations(
      { status: "completed", started_at: START, completed_at: "2026-01-01T00:01:00Z", waited_ms: 90_000 },
      NOW,
    );
    expect(d).toEqual({ total: 60_000, active: 0, waiting: 60_000 });
  });

  it("has no durations without a Total", () => {
    expect(
      iterationDurations({ status: "skipped", started_at: null, completed_at: null }, NOW),
    ).toBeNull();
  });
});

describe("displayedDurations", () => {
  it("keeps Total = Active + Waiting in whole seconds once each is rounded", () => {
    // 198.4 s = 62.9 s + 135.5 s: rounding each on its own would print 198 != 63 + 136.
    const d = displayedDurations({ total: 198_400, active: 62_900, waiting: 135_500 }, false);
    expect(d).toEqual({ total: 198_000, active: 62_000, waiting: 136_000 });
    expect(d.active + d.waiting).toBe(d.total);
  });

  it("rounds Total and Waiting as Stats › Performance does", () => {
    // The FP's finished iteration: Stats reads 4m13s, Waiting 2m16s, Active 1m57s.
    const d = displayedDurations({ total: 252_738, active: 117_046, waiting: 135_692 }, false);
    expect(d).toEqual({ total: 253_000, active: 117_000, waiting: 136_000 });
  });

  it("derives Active as Stats › Performance does (`active_millis`, same figures in its test)", () => {
    const d = displayedDurations({ total: 174_783, active: 84_408, waiting: 90_375 }, false);
    expect(d).toEqual({ total: 175_000, active: 85_000, waiting: 90_000 });
  });

  it("keeps Active still while a wait is open, whatever the tick", () => {
    const active = 40_300;
    for (let x = 0; x < 2_000; x += 100) {
      const total = 68_800 + x;
      const d = displayedDurations({ total, active, waiting: total - active }, true);
      expect(d.active).toBe(40_000);
      expect(d.active + d.waiting).toBe(d.total);
    }
  });

  it("keeps Waiting still while the iteration works", () => {
    const waiting = 135_500;
    for (let x = 0; x < 2_000; x += 100) {
      const total = 198_400 + x;
      const d = displayedDurations({ total, active: total - waiting, waiting }, false);
      expect(d.waiting).toBe(136_000);
    }
  });
});

describe("lapNeverStarted", () => {
  const working = { iter: 1, status: "running", started_at: START, completed_at: null };
  const waits = { iter: 2, status: "waiting", started_at: null, completed_at: null };
  const restarted = { iter: 3, status: "waiting", started_at: START, completed_at: null };
  const node = { status: "running", iter: 1, iterations: [working, waits, restarted] } as never;

  it("tells the item that waits for its first slot, not the ones that started", () => {
    expect([1, 2, 3].map((iter) => lapNeverStarted(node, iter))).toEqual([false, true, false]);
  });

  it("tells the current lap that opened no row, and no other", () => {
    const loop = { status: "waiting", iter: 2, iterations: [working] } as never;
    expect([1, 2, 3].map((iter) => lapNeverStarted(loop, iter))).toEqual([false, true, false]);
  });
});

describe("nodeIterationTimings", () => {
  const row = { iter: 1, status: "running", started_at: START, completed_at: null };

  // CORE-527: the row a throttled Restart leaves `running` stops counting.
  it("reads the current iteration of a waiting node as waiting, no longer live", () => {
    const [it0] = nodeIterationTimings({
      status: "waiting",
      iter: 1,
      started_at: START,
      completed_at: null,
      iterations: [row],
    } as never);
    expect(it0.status).toBe("waiting");
    expect(iterationIsLive(it0.status)).toBe(false);
  });

  it("keeps the row's status otherwise", () => {
    const [it0] = nodeIterationTimings({
      status: "running",
      iter: 1,
      started_at: START,
      completed_at: null,
      iterations: [row],
    } as never);
    expect(it0.status).toBe("running");
  });

  // CORE-675: the times of the node are those of the item at work.
  it("leaves an item that waits for a slot without dates", () => {
    const working = { iter: 1, status: "running", started_at: START, completed_at: null };
    const waits = { iter: 2, status: "waiting", started_at: null, completed_at: null };
    const at = (iter: number, status: string) =>
      nodeIterationTimings({ status, iter, started_at: START, completed_at: null, iterations: [working, waits] } as never);
    expect(at(1, "running")).toEqual([working, waits]);
    expect(at(2, "waiting")).toEqual([working, waits]);
  });

  // CORE-684: a launch that failed, or that waits for a slot, opens no row.
  describe("on a lap that never started", () => {
    const done = { iter: 1, status: "completed", started_at: START, completed_at: "2026-01-01T00:01:00Z" };
    const at = (status: string, iterations: unknown[]) =>
      nodeIterationTimings({
        status,
        iter: 2,
        started_at: START,
        completed_at: "2026-01-01T00:01:00Z",
        iterations,
      } as never);

    it.each(["interrupted", "waiting"])("adds the current lap of an %s node, without dates", (status) => {
      expect(at(status, [done])).toEqual([done, { iter: 2, status, started_at: null, completed_at: null }]);
    });

    it("adds nothing for a pending node, nor when the lap has its row", () => {
      expect(at("pending", [done])).toEqual([done]);
      const died = { iter: 2, status: "interrupted", started_at: START, completed_at: null };
      expect(at("interrupted", [done, died])).toEqual([done, died]);
    });
  });
});
