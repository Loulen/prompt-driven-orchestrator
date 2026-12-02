import { describe, expect, it } from "vitest";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";
import type { OpenPipeline } from "../store/editState";
import { INITIAL_DRAFT_STATE } from "../store/draftSession";
import { changesLabel, draftLaunch, lastVersionOf, savedOn, versionLabel } from "./versions";

function entry(id: string, version?: { number: number; title: string }): PipelineListEntry {
  return {
    id,
    name: id,
    scope: "instance",
    path: `/p/${id}.yaml`,
    node_count: 2,
    modified: null,
    variables: {},
    prompt_required: false,
    validation: { kind: "all" },
    ...(version ? { version } : {}),
  };
}

function tab(id: string, changes: number, patch: Partial<OpenPipeline> = {}): OpenPipeline {
  return {
    id,
    scope: "instance",
    pipeline: { name: id, variables: {}, nodes: [], edges: [] },
    prompts: {},
    diagnostics: [],
    dirty: changes > 0,
    externalDirty: false,
    draft: { ...INITIAL_DRAFT_STATE, synced: true, canWrite: true, changes },
    ...patch,
  };
}

describe("versions", () => {
  it("labels a version by its number, and its title when it has one", () => {
    expect(versionLabel({ number: 7, title: "Add reviewer loop" })).toBe("v7 · Add reviewer loop");
    expect(versionLabel({ number: 7, title: "v7" })).toBe("v7");
    expect(changesLabel(1)).toBe("1 change");
    expect(changesLabel(3)).toBe("3 changes");
  });

  it("reads a pipeline listed before the versions as v1", () => {
    expect(lastVersionOf([entry("flow")], "flow")).toEqual({ number: 1, title: "v1" });
    expect(lastVersionOf([entry("flow", { number: 8, title: "external edit" })], "flow").number).toBe(8);
  });

  it("asks about a launch only when the open draft has changes", () => {
    const pipelines = [entry("flow", { number: 8, title: "external edit" })];
    expect(draftLaunch("flow", [tab("flow", 3)], pipelines)).toEqual({
      tabId: "flow",
      pipelineName: "flow",
      changes: 3,
      next: 9,
      last: { number: 8, title: "external edit" },
    });
    expect(draftLaunch("flow", [tab("flow", 0)], pipelines)).toBeNull();
    expect(draftLaunch("flow", [], pipelines)).toBeNull();
    expect(draftLaunch("flow", [tab("flow", 2, { runId: "r1" })], pipelines)).toBeNull();
  });

  it("says the day a version was saved", () => {
    expect(savedOn("2026-10-14T09:00:00")).toBe("Oct 14");
  });
});
