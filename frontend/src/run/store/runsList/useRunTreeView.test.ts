import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { Project } from "../../../workspace/model/project";
import { useRunTreeView } from "./useRunTreeView";
import { fetchArchivedRuns } from "../../api/runs";

// The daemon keeps 2 archived Runs; 1 of them under any Date filter.
vi.mock("../../api/runs", () => ({
  fetchArchivedRuns: vi.fn(async (query: string) => ({
    runs: [],
    total: new URLSearchParams(query).has("date_from") ? 1 : 2,
  })),
}));

function run(
  runId: string,
  attributes?: Record<string, string>,
  repo = "/repo",
  projectId?: string,
): RunListEntry {
  return {
    run_id: runId,
    pipeline_name: "solo",
    status: "running",
    stalled: false,
    started_at: "2026-09-28T00:00:00Z",
    effective_repo: repo,
    project_id: projectId,
    attributes,
  };
}

describe("useRunTreeView", () => {
  it("keeps only the Runs carrying the attributes an extension's filter asks for", () => {
    const runs = [run("hers", { "test/started_by": "alice" }), run("mine")];
    const { result } = renderHook(() => useRunTreeView(runs, null));
    expect(result.current.filteredRuns.map((r) => r.run_id)).toEqual(["hers", "mine"]);
    expect(result.current.filterActive).toBe(false);

    act(() => result.current.setAttributeFilter({ "test/started_by": "alice" }));
    expect(result.current.filteredRuns.map((r) => r.run_id)).toEqual(["hers"]);
    expect(result.current.filterActive).toBe(true);

    act(() => result.current.setAttributeFilter({}));
    expect(result.current.filteredRuns).toHaveLength(2);
  });

  it("keeps only the Runs of a Projet carrying the attributes of the projects/filter (#31)", () => {
    // ADR-0087: the Projet recorded on each Run, not its repository's.
    const runs = [
      run("core", undefined, "/repos/shared", "p1"),
      run("ext", undefined, "/repos/shared", "p2"),
      run("loose", undefined, "/repos/shared"),
    ];
    const projects = [
      { id: "p1", name: "Core", members: ["/repos/shared"], attributes: { "test/team": "core" } },
      { id: "p2", name: "Ext", members: ["/repos/shared"] },
    ] as unknown as Project[];
    const { result } = renderHook(() => useRunTreeView(runs, null, projects));
    expect(result.current.filteredRuns).toHaveLength(3);

    act(() => result.current.setProjectFilter({ "test/team": "core" }));
    expect(result.current.filteredRuns.map((r) => r.run_id)).toEqual(["core"]);
    expect(result.current.filterActive).toBe(true);

    act(() => result.current.setProjectFilter({}));
    expect(result.current.filteredRuns).toHaveLength(3);
  });

  it("applies the Date filter to the active Runs, and sends it to the daemon for the archived ones", async () => {
    const long = { ...run("long"), started_at: "2020-01-01T12:00:00Z" };
    const fresh = { ...run("fresh"), started_at: new Date().toISOString() };
    const { result } = renderHook(() => useRunTreeView([long, fresh], null));
    await waitFor(() => expect(result.current.archivedCount).toBe(2));

    act(() =>
      result.current.setRunFilter({
        ...result.current.runFilter,
        date: { mode: "started", range: { preset: "today" } },
      }),
    );
    expect(result.current.filteredRuns.map((r) => r.run_id)).toEqual(["fresh"]);
    expect(result.current.filterActive).toBe(true);
    await waitFor(() => expect(result.current.archivedCount).toBe(1));
    const asked = new URLSearchParams(vi.mocked(fetchArchivedRuns).mock.calls.at(-1)![0]);
    expect(asked.get("date_mode")).toBe("started");
  });

  it("searches the listed Runs with the filter, and never keeps the search", () => {
    const runs = [{ ...run("a"), name: "Retro week" }, { ...run("b"), name: "Disk sweep" }];
    const { result } = renderHook(() => useRunTreeView(runs, null));
    act(() => result.current.setSearch("retro"));
    expect(result.current.filteredRuns.map((r) => r.run_id)).toEqual(["a"]);
    expect(result.current.searching).toBe(true);
    act(() => result.current.closeSearch());
    expect(result.current.filteredRuns).toHaveLength(2);
    expect(localStorage.getItem("pdo.runs.filter")).not.toContain("retro");
  });
});
