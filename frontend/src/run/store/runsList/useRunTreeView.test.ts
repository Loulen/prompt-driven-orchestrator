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

  it("opens Archived when a search finds archived Runs alone, and leaves it be otherwise", async () => {
    const runs = [{ ...run("a"), name: "Retro week" }];
    const { result } = renderHook(() => useRunTreeView(runs, null));
    await waitFor(() => expect(result.current.archivedCount).toBe(2));
    expect(result.current.archivedOpen).toBe(false);

    // The listed Run matches: Archived stays folded.
    act(() => result.current.setSearch("retro"));
    await waitFor(() =>
      expect(new URLSearchParams(vi.mocked(fetchArchivedRuns).mock.calls.at(-1)![0]).get("q")).toBe("retro"),
    );
    expect(result.current.archivedOpen).toBe(false);

    // Only the archived Runs match: the section opens on them.
    act(() => result.current.setSearch("zbra"));
    await waitFor(() => expect(result.current.archivedOpen).toBe(true));

    // Folded again by the reader, it stays folded once the folded section's count comes back.
    const calls = vi.mocked(fetchArchivedRuns).mock.calls.length;
    act(() => result.current.setArchivedOpen(false));
    await waitFor(() => expect(vi.mocked(fetchArchivedRuns).mock.calls.length).toBeGreaterThan(calls));
    await act(async () => {});
    expect(result.current.archivedOpen).toBe(false);
  });

  it("folds Archived again when the search that opened it ends, never one the reader opened", async () => {
    const runs = [{ ...run("a"), name: "Retro week" }];
    const { result } = renderHook(() => useRunTreeView(runs, null));
    await waitFor(() => expect(result.current.archivedCount).toBe(2));

    // Opened by the search: emptied (Escape), the list is back as it was.
    act(() => result.current.setSearch("zbra"));
    await waitFor(() => expect(result.current.archivedOpen).toBe(true));
    act(() => result.current.setSearch(""));
    expect(result.current.archivedOpen).toBe(false);

    // Opened by the reader: the end of a search leaves it open.
    act(() => result.current.setArchivedOpen(true));
    act(() => result.current.setSearch("zbra"));
    await waitFor(() =>
      expect(new URLSearchParams(vi.mocked(fetchArchivedRuns).mock.calls.at(-1)![0]).get("q")).toBe("zbra"),
    );
    await act(async () => {});
    act(() => result.current.setSearch(""));
    expect(result.current.archivedOpen).toBe(true);
  });

  it("leaves Archived open after the search when the reader took it over", async () => {
    const runs = [{ ...run("a"), name: "Retro week" }];
    const { result } = renderHook(() => useRunTreeView(runs, null));
    await waitFor(() => expect(result.current.archivedCount).toBe(2));
    act(() => result.current.setSearch("zbra"));
    await waitFor(() => expect(result.current.archivedOpen).toBe(true));
    // Folded then opened again by hand: the section is the reader's now.
    act(() => result.current.setArchivedOpen(false));
    act(() => result.current.setArchivedOpen(true));
    act(() => result.current.setSearch(""));
    expect(result.current.archivedOpen).toBe(true);
  });

  it("leaves Archived open after the search when a Run selected in it is archived", async () => {
    const runs = [{ ...run("a"), name: "Retro week" }];
    const { result, rerender } = renderHook(
      ({ selected }) => useRunTreeView(runs, selected, [], [], [], selected !== null),
      { initialProps: { selected: null as string | null } },
    );
    await waitFor(() => expect(result.current.archivedCount).toBe(2));
    act(() => result.current.setSearch("zbra"));
    await waitFor(() => expect(result.current.archivedOpen).toBe(true));
    rerender({ selected: "z1" });
    act(() => result.current.setSearch(""));
    expect(result.current.archivedOpen).toBe(true);
  });
});
