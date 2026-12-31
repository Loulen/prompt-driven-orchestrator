import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, render } from "@testing-library/react";
import type { Node, NodeChange } from "@xyflow/react";
import EditCanvas from "./EditCanvas";
import { useEditStore } from "../store/editStore";
import type { OpenPipeline } from "../store/editState";
import type { RunState } from "../../shared/generated/RunState";
import type { EditorPipelineDef } from "../model/pipeline";

// CORE-710: React Flow hides a card given without the size it measured, until it
// measures it again; a click in that gap falls on the background. Each re-read of
// a Run at work must therefore hand the cards over with their size.

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

// <ReactFlow> as what the canvas gives it: its nodes, and the way it reports a size.
const flow = vi.hoisted(() => ({
  nodes: [] as Node[],
  onNodesChange: (() => {}) as (changes: NodeChange[]) => void,
}));
vi.mock("@xyflow/react", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@xyflow/react")>()),
  ReactFlow: (props: { nodes: Node[]; onNodesChange: (changes: NodeChange[]) => void }) => {
    Object.assign(flow, { nodes: props.nodes, onNodesChange: props.onNodesChange });
    return null;
  },
}));

vi.mock("../../skill/api/bank", () => ({
  fetchSkillBank: vi.fn().mockResolvedValue({ skills: [], folders: [], root_path: "" }),
}));
vi.mock("../../settings/api/settings", () => ({
  fetchLibrary: vi.fn().mockResolvedValue([]),
}));
vi.mock("../../settings/api/agentProfiles", () => ({
  fetchAgentProfiles: vi.fn().mockResolvedValue({ profiles: [] }),
}));
vi.mock("../../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../run/api/runPipeline")>()),
  fetchRunPipeline: vi.fn().mockRejectedValue(new Error("offline")),
  fetchRunPipelineOverwritePreview: vi.fn().mockRejectedValue(new Error("offline")),
}));
vi.mock("../../workspace/api/projects", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../workspace/api/projects")>()),
  fetchProjects: vi.fn().mockResolvedValue([]),
}));

const node = (id: string, y: number) => ({
  id,
  name: id,
  type: "agent" as const,
  interactive: false,
  inputs: [],
  outputs: [{ name: "out" }],
  view: { x: 0, y },
});

const PIPELINE: EditorPipelineDef = {
  name: "p",
  version: "1.0",
  variables: {},
  nodes: [node("a", 0), node("b", 140)],
  edges: [{ source: { node: "a", port: "out" }, target: { node: "b", port: "in" } }],
  loops: [{ id: "lap", kind: "bounded", members: ["a", "b"], max_iter: 5 }],
};

const run = (status: "running" | "completed", iter: number) =>
  ({
    loop_states: {},
    foreach_states: {},
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    run_id: "r1",
    status: "running",
    pipeline_name: "p",
    input: null,
    started_at: null,
    completed_at: null,
    nodes: { a: { node_id: "a", status, iter, iterations: [], started_at: null, completed_at: null } },
    edges: [],
    node_defs: [],
  }) as unknown as RunState;

const canvas = (state: RunState) => <EditCanvas libraryEntries={[]} onLibraryDelete={() => {}} runState={state} />;

beforeEach(() => {
  localStorage.clear();
  useEditStore.setState({
    openTabs: [
      { id: "__run__r1", scope: "run", runId: "r1", pipeline: PIPELINE, prompts: {}, diagnostics: [], dirty: false, externalDirty: false, libraryId: null, libraryScope: null } as OpenPipeline,
    ],
    activeTabId: "__run__r1",
    selection: { kind: "none", id: null },
  });
});

describe("the cards of a Run at work", () => {
  it("keep the size React Flow measured when the Run's state changes", () => {
    const { rerender } = render(canvas(run("running", 1)));
    const ids = flow.nodes.map((n) => n.id);
    expect(ids).toEqual(["region-lap", "region-chrome-lap", "a", "b"]);
    const size = { width: 208, height: 49 };
    act(() => flow.onNodesChange(ids.map((id) => ({ id, type: "dimensions", dimensions: size }))));
    const before = flow.nodes;
    expect(before.map((n) => n.measured)).toEqual(ids.map(() => size));

    rerender(canvas(run("completed", 2)));

    // The new state is on the cards, and none lost its size.
    expect(flow.nodes).not.toBe(before);
    expect(flow.nodes.find((n) => n.id === "a")?.data).toMatchObject({ status: "completed", run: { iter: 2 } });
    expect(flow.nodes.map((n) => [n.id, n.measured])).toEqual(ids.map((id) => [id, size]));
  });
});
