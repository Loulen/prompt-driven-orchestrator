// CORE-376 — the Sélection is the active tab of the canvas: one row
// highlighted across the lists, the Presence on its Run, the address its link.
import { describe, expect, it } from "vitest";
import type { OpenPipeline } from "../pipeline/store/editState";
import { formatPipelineLink, parsePipelineLink } from "../shared/extensions/deepLink";
import {
  addressOf,
  addressShows,
  contextRunOf,
  HOME,
  isBareAddress,
  selectedPipelineOf,
  selectedRunOf,
  selectedTriggerOf,
  selectionOf,
  type Selection,
} from "./selection";

function tab(id: string, extra: Partial<OpenPipeline> = {}): OpenPipeline {
  return {
    id,
    scope: "instance",
    pipeline: { nodes: [], edges: [] },
    prompts: {},
    diagnostics: [],
    dirty: false,
    externalDirty: false,
    libraryId: null,
    libraryScope: null,
    ...extra,
  } as unknown as OpenPipeline;
}

const runTab = tab("__run__r1", { scope: "run", runId: "r1" });
const none = { shownPage: null, triggerId: null, triggerTabId: null };

/** The rows highlighted across the three lists. */
function highlighted(selection: Selection): string[] {
  return [selectedRunOf(selection), selectedPipelineOf(selection), selectedTriggerOf(selection)].filter(
    (id): id is string => id != null,
  );
}

describe("selectionOf", () => {
  it("a Run tab selects its Run: its row only, and the Presence on it", () => {
    const selection = selectionOf({ ...none, activeTab: runTab });
    expect(selection).toEqual({ kind: "run", runId: "r1" });
    expect(highlighted(selection)).toEqual(["r1"]);
  });

  it("a Pipeline opened after a Run selects the Pipeline alone: the Run leaves", () => {
    const selection = selectionOf({ ...none, activeTab: tab("deploy") });
    expect(selection).toEqual({ kind: "pipeline", scope: "instance", id: "deploy" });
    expect(highlighted(selection)).toEqual(["deploy"]);
    expect(selectedRunOf(selection)).toBeNull();
  });

  it("a Pipeline opened by a Trigger selects the Trigger, not the Pipeline", () => {
    const selection = selectionOf({ activeTab: tab("deploy"), shownPage: null, triggerId: "t1", triggerTabId: "deploy" });
    expect(highlighted(selection)).toEqual(["t1"]);
    expect(addressOf(selection)).toBe("#/pipelines/instance/deploy");
  });

  it("a Trigger whose Pipeline has not opened yet is still the one selected", () => {
    const selection = selectionOf({ activeTab: runTab, shownPage: null, triggerId: "t1", triggerTabId: "deploy" });
    expect(highlighted(selection)).toEqual(["t1"]);
  });

  it("no tab active, or a mounted page's tab shown, is the home: nothing highlighted", () => {
    expect(selectionOf({ ...none, activeTab: null })).toEqual(HOME);
    expect(selectionOf({ ...none, activeTab: runTab, shownPage: "design" })).toEqual(HOME);
    expect(highlighted(HOME)).toEqual([]);
  });

  it("a version of a Pipeline highlights no row and has no address of its own", () => {
    const version = tab("deploy@v2", {
      version: { pipelineId: "deploy", number: 2, title: "", author: null, savedAt: "" },
    } as Partial<OpenPipeline>);
    const selection = selectionOf({ ...none, activeTab: version });
    expect(highlighted(selection)).toEqual([]);
    expect(addressOf(selection)).toBe("");
  });
});

describe("addressOf", () => {
  it("says the Run, the Pipeline with its scope, or nothing for the home", () => {
    expect(addressOf({ kind: "run", runId: "r1" })).toBe("#/runs/r1");
    expect(addressOf({ kind: "pipeline", scope: "library", id: "deploy" })).toBe("#/pipelines/library/deploy");
    expect(addressOf(HOME)).toBe("");
  });
});

describe("addressShows", () => {
  it("knows the bare address in its spellings", () => {
    expect(isBareAddress("")).toBe(true);
    expect(isBareAddress("#")).toBe(true);
    expect(isBareAddress("#/")).toBe(true);
    expect(addressShows("#/", "")).toBe(true);
    expect(addressShows("#/runs/r1", "")).toBe(false);
  });

  it("keeps a link toward a node of the Run selected", () => {
    expect(addressShows("#/runs/r1/nodes/design", "#/runs/r1")).toBe(true);
    expect(addressShows("#/runs/r2", "#/runs/r1")).toBe(false);
  });

  it("tells two Pipelines of the same id apart by their scope", () => {
    expect(addressShows("#/pipelines/repo/deploy", "#/pipelines/repo/deploy")).toBe(true);
    expect(addressShows("#/pipelines/library/deploy", "#/pipelines/repo/deploy")).toBe(false);
  });

  it("knows the link of a mounted page shown", () => {
    expect(addressShows("#/pages/conges", "#/pages/conges")).toBe(true);
    expect(addressShows("#/pages/notes", "#/pages/conges")).toBe(false);
    expect(addressShows("", "#/pages/conges")).toBe(false);
  });
});

describe("the Pipeline link", () => {
  it("round-trips its scope and its id", () => {
    expect(parsePipelineLink(formatPipelineLink("library", "a b"))).toEqual({ scope: "library", id: "a b" });
    expect(parsePipelineLink("https://pdo.example/#/pipelines/repo/deploy")).toEqual({ scope: "repo", id: "deploy" });
  });

  it("needs both its scope and its id", () => {
    expect(parsePipelineLink("#/pipelines/deploy")).toBeNull();
    expect(parsePipelineLink("#/pipelines/repo/deploy/extra")).toBeNull();
    expect(parsePipelineLink("#/runs/r1")).toBeNull();
  });
});

describe("contextRunOf: the Run the extensions are given", () => {
  const r1 = { run_id: "r1" };

  it("is the Run of the Sélection, once its state is the one loaded", () => {
    expect(contextRunOf({ kind: "run", runId: "r1" }, r1, false)).toBe(r1);
    expect(contextRunOf({ kind: "run", runId: "r2" }, r1, false)).toBeNull();
  });

  it("is none when the Sélection is a Pipeline, a Trigger or the home", () => {
    expect(contextRunOf({ kind: "pipeline", scope: "instance", id: "p" }, r1, false)).toBeNull();
    expect(contextRunOf({ kind: "trigger", triggerId: "t", scope: "instance", pipelineId: "p" }, r1, false)).toBeNull();
    expect(contextRunOf(HOME, r1, false)).toBeNull();
  });

  it("stays the Run a mounted page's tab was opened over", () => {
    expect(contextRunOf(HOME, r1, true)).toBe(r1);
    expect(contextRunOf(HOME, null, true)).toBeNull();
  });
});
