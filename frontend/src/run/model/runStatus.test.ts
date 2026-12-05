import { describe, it, expect } from "vitest";
import { isLiveRun, isTerminalRun } from "./runStatus";
import type { RunStatus } from "../../shared/generated/RunStatus";

// The full status universe — kept exhaustive so a new RunStatus variant forces
// a decision here (#316).
const ALL_STATUSES = {
  running: true,
  awaiting_user: true,
  completed: true,
  failed: true,
  skipped: true,
  halted: true,
  paused: true,
  archived: true,
  waiting_for_runner: true,
  preparing: true,
} satisfies Record<RunStatus, true>;
const ALL = Object.keys(ALL_STATUSES) as RunStatus[];

const LIVE: RunStatus[] = ["running", "awaiting_user", "paused", "waiting_for_runner", "preparing"];

describe("isLiveRun / isTerminalRun", () => {
  it("isTerminalRun is the exact complement of isLiveRun for every status", () => {
    for (const s of ALL) {
      expect(isTerminalRun(s)).toBe(!isLiveRun(s));
    }
  });

  it("live statuses are {running, awaiting_user, paused, waiting_for_runner, preparing}", () => {
    for (const s of ALL) {
      expect(isLiveRun(s)).toBe(LIVE.includes(s));
    }
  });

  it("terminal statuses are {completed, failed, skipped, halted, archived} — INCLUDING archived", () => {
    const terminal = ALL.filter(isTerminalRun);
    expect(new Set(terminal)).toEqual(
      new Set(["completed", "failed", "skipped", "halted", "archived"]),
    );
    // Load-bearing gotcha: `isTerminalRun("archived")` is true — the shell
    // action must exclude archived on top of the terminal check.
    expect(isTerminalRun("archived")).toBe(true);
  });
});
