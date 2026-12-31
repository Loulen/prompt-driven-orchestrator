import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { keepsSession, liveSession, openedFrom, withSessions } from "./listedSessions";
import { EMPTY_RUN_FILTER, activeFilterCount, runFilterOptions, runMatchesFilter } from "./runFilter";

const run = (run_id: string, over: Partial<RunListEntry> = {}): RunListEntry => ({
  run_id,
  pipeline_name: "ship",
  status: "running",
  stalled: false,
  started_at: "2026-12-31T10:00:00Z",
  effective_repo: "/repos/shop",
  ...over,
});
const session = (run_id: string, over: Partial<RunListEntry> = {}) =>
  run(run_id, { pipeline_name: "Notes", session: { extension: "demo", kind: "Canvas", name: "Sprint board" }, ...over });

describe("the Runs de session of the Runs list", () => {
  it("are left out by default, among the Runs when shown, alone with « Only »", () => {
    const both = [run("r"), session("s")];
    const kept = (shown: "hidden" | "shown" | "only") => both.filter((r) => keepsSession(shown, r)).map((r) => r.run_id);
    expect([kept("hidden"), kept("shown"), kept("only")]).toEqual([["r"], ["r", "s"], ["s"]]);
    expect(runMatchesFilter(both[1], EMPTY_RUN_FILTER)).toBe(false);
  });

  it("count as one filter, shown or alone", () => {
    const count = (sessions: "hidden" | "shown" | "only") => activeFilterCount({ ...EMPTY_RUN_FILTER, sessions });
    expect([count("hidden"), count("shown"), count("only")]).toEqual([0, 1, 1]);
  });

  it("offer no Pipeline, and pass none asked for", () => {
    const options = runFilterOptions([run("r"), session("s")], []);
    expect(options.pipeline.map((o) => o.value)).toEqual(["ship"]);
    const asked = { ...EMPTY_RUN_FILTER, sessions: "shown" as const, pipelines: ["Notes"] };
    expect(runMatchesFilter(session("s"), asked)).toBe(false);
  });

  it("say what opened them, by its name when there is one", () => {
    expect(openedFrom({ kind: "Canvas", name: "Sprint board" })).toBe("Canvas · Sprint board");
    expect(openedFrom({ kind: "Support agent" })).toBe("Support agent");
  });

  it("join the Runs by their start, the Runs keeping their order", () => {
    const waiting = run("waiting", { started_at: null });
    const runs = [waiting, run("new", { started_at: "2026-12-31T12:00:00Z" }), run("old", { started_at: "2026-12-31T08:00:00Z" })];
    const sessions = [session("s2", { started_at: "2026-12-31T13:00:00Z" }), session("s1", { started_at: "2026-12-31T09:00:00Z" }), session("s0", { started_at: "2026-12-30T09:00:00Z" })];
    expect(withSessions(runs, sessions).map((r) => r.run_id)).toEqual(["waiting", "s2", "new", "s1", "old", "s0"]);
    expect(withSessions(runs, [])).toBe(runs);
  });

  it("live until they end", () => {
    expect(liveSession(session("s", { status: "awaiting_user" }))).toBe(true);
    expect(liveSession(session("s", { status: "halted" }))).toBe(false);
    expect(liveSession(run("r"))).toBe(false);
  });
});
