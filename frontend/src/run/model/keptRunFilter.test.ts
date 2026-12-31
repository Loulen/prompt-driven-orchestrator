import { beforeEach, describe, expect, it } from "vitest";
import { NOTHING_KEPT, loadKeptRunFilter, saveKeptRunFilter } from "./keptRunFilter";
import { EMPTY_RUN_FILTER } from "./runFilter";

describe("keptRunFilter — the filter kept by the browser (CORE-377)", () => {
  beforeEach(() => localStorage.clear());

  it("keeps every axis and the extensions' filters, the Date excepted", () => {
    saveKeptRunFilter({
      filter: {
        projects: ["project:x"],
        pipelines: ["p1", "p2"],
        launchers: ["__manual__"],
        date: { mode: "started", range: { preset: "today" } },
        sessions: "only",
      },
      attributes: { "acme/k": "v" },
      projectAttributes: { "acme/team": "a" },
    });
    expect(loadKeptRunFilter()).toEqual({
      filter: { ...EMPTY_RUN_FILTER, projects: ["project:x"], pipelines: ["p1", "p2"], launchers: ["__manual__"], sessions: "only" },
      attributes: { "acme/k": "v" },
      projectAttributes: { "acme/team": "a" },
    });
  });

  it("reads nothing kept, or what does not read, as no filter", () => {
    expect(loadKeptRunFilter()).toEqual(NOTHING_KEPT);
    localStorage.setItem("pdo.runs.filter", "{not json");
    expect(loadKeptRunFilter()).toEqual(NOTHING_KEPT);
    localStorage.setItem("pdo.runs.filter", JSON.stringify({ pipelines: ["p", 3], attributes: [1] }));
    expect(loadKeptRunFilter().filter.pipelines).toEqual(["p"]);
    expect(loadKeptRunFilter().attributes).toEqual({});
  });

  it("hides the sessions when what was kept says nothing it knows", () => {
    localStorage.setItem("pdo.runs.filter", JSON.stringify({ projects: ["project:x"], sessions: "all" }));
    expect(loadKeptRunFilter().filter).toEqual({ ...EMPTY_RUN_FILTER, projects: ["project:x"] });
  });
});
