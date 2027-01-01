import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { isSearching, runMatchesSearch, searchRun } from "./runListSearch";

const run: RunListEntry = {
  run_id: "20261130-190153-4a98277",
  name: "Retro week 17",
  pipeline_name: "implement-loop",
  status: "completed",
  stalled: false,
  started_at: null,
  effective_repo: "/r",
};

describe("runListSearch — the Recherche de Runs (CORE-377)", () => {
  it("finds a Run by a few letters of its name, its Pipeline or its id", () => {
    expect(runMatchesSearch(run, "retro")).toBe(true);
    expect(runMatchesSearch(run, "loop")).toBe(true);
    expect(runMatchesSearch(run, "4a98")).toBe(true);
    expect(runMatchesSearch(run, "zzz")).toBe(false);
  });

  it("says which letters it found, to underline them", () => {
    expect(searchRun(run, "ret")).toEqual({ name: [0, 1, 2], pipeline: [] });
    expect(searchRun(run, "loop")).toEqual({ name: [], pipeline: [10, 11, 12, 13] });
    expect(searchRun(run, "4a98")).toEqual({ name: [], pipeline: [] });
  });

  it("finds every Run with a blank query", () => {
    expect(isSearching("  ")).toBe(false);
    expect(runMatchesSearch(run, " ")).toBe(true);
  });

  it("finds a Run de session by what opened it, not by its Pipeline", () => {
    const session: RunListEntry = {
      ...run,
      name: "Naming ideas",
      pipeline_name: "zebra",
      session: { extension: "demo", kind: "Canvas", name: "Sprint board" },
    };
    expect(searchRun(session, "sprint")).toEqual({ name: [], pipeline: [9, 10, 11, 12, 13, 14] });
    expect(runMatchesSearch(session, "zebra")).toBe(false);
  });
});
