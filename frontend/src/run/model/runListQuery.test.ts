import { describe, expect, it } from "vitest";
import { archivedQueryString } from "./runListQuery";
import { EMPTY_RUN_FILTER } from "./runFilter";

const nothing = { filter: EMPTY_RUN_FILTER, attributes: {}, projectAttributes: {}, search: "" };

describe("runListQuery — the query of the section Archived (CORE-377)", () => {
  it("asks for the archived Runs alone, by page", () => {
    expect(archivedQueryString(nothing, { offset: 50, limit: 50 })).toBe("archived=only&offset=50&limit=50");
  });

  it("carries the filter, the extensions' filters and the search", () => {
    const query = archivedQueryString(
      {
        filter: { ...EMPTY_RUN_FILTER, projects: ["project:x"], pipelines: ["a b", "c"], launchers: ["__manual__"] },
        attributes: { "acme/k": "v" },
        projectAttributes: { "acme/team": "t" },
        search: " retro ",
      },
      { offset: 0, limit: 50 },
    );
    const params = new URLSearchParams(query);
    expect(params.getAll("pipeline")).toEqual(["a b", "c"]);
    expect(params.getAll("project")).toEqual(["project:x"]);
    expect(params.getAll("launched_by")).toEqual(["__manual__"]);
    expect(params.get("attr.acme/k")).toBe("v");
    expect(params.get("project_attr.acme/team")).toBe("t");
    expect(params.get("q")).toBe("retro");
  });

  it("sends the Date as the instants of the browser's days", () => {
    const now = new Date(2026, 10, 30, 15);
    const filter = { ...EMPTY_RUN_FILTER, date: { mode: "started" as const, range: { preset: "today" as const } } };
    const params = new URLSearchParams(archivedQueryString({ ...nothing, filter }, { offset: 0, limit: 50 }, now));
    expect(params.get("date_mode")).toBe("started");
    expect(params.get("date_from")).toBe(new Date(2026, 10, 30).toISOString());
    expect(params.get("date_to")).toBe(new Date(2026, 11, 1).toISOString());
  });

  it("asks for the archived sessions as the « Sessions » filter says", () => {
    const asked = (sessions: "hidden" | "shown" | "only") =>
      new URLSearchParams(
        archivedQueryString(
          { filter: { ...EMPTY_RUN_FILTER, sessions }, attributes: {}, projectAttributes: {}, search: "" },
          { offset: 0, limit: 50 },
        ),
      ).get("sessions");
    expect([asked("hidden"), asked("shown"), asked("only")]).toEqual([null, "shown", "only"]);
  });
});
