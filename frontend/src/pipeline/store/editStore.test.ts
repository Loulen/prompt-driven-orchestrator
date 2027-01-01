import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { useEditStore } from "./editStore";
import { serializePipeline } from "../../lib/serializePipeline";
import type { OpenPipeline, Selection } from "./editState";
import { generatedRegionId } from "../../lib/loopRegions";
import { pipelinesEquivalent } from "../../hooks/useLibraryPipelines";
import { ApiError } from "../../shared/http/client";
import { fetchRunPipeline, overwriteDefaultPipelineFromRun, saveRunPipeline } from "../../run/api/runPipeline";
import { setRegionMaxCost } from "../../run/api/commands";
import { fetchRun } from "../../run/api/runs";
import type { RunState } from "../../shared/generated/RunState";
import { savePipeline, fetchPipeline, fetchPipelines, deletePipeline, renamePipeline } from "../api/pipelines";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import type { EditorNodeDef, EditorPipelineDef } from "../model/pipeline";
import { legacyScope } from "../../test/legacy";
import { INITIAL_DRAFT_STATE } from "./draftSession";
import { useMountedPages } from "../../platform/store/mountedPages";
import type { ListedPageMount } from "../../platform/api/pages";

vi.mock("../../settings/api/settings", async (importOriginal) => ({
  // Keep the real `ApiError` (a value the store reads via `instanceof`) while
  // stubbing the network wrappers the store calls.
  ...(await importOriginal<typeof import("../../settings/api/settings")>()),
  fetchPipelines: vi.fn().mockResolvedValue([]),
  fetchPipeline: vi.fn().mockResolvedValue({
    scope: "repo",
    pipeline: {
      name: "test",
      version: "1.0",
      variables: {},
      nodes: [],
      edges: [],
    },
    prompts: {},
    diagnostics: [],
  }),
  fetchRunPipeline: vi.fn().mockResolvedValue({
    scope: "run",
    pipeline: {
      name: "test",
      version: "1.0",
      variables: {},
      nodes: [],
      edges: [],
    },
    prompts: {},
    diagnostics: [],
  }),
  savePipeline: vi.fn().mockResolvedValue({ ok: true }),
  saveRunPipeline: vi.fn().mockResolvedValue(undefined),
  overwriteDefaultPipelineFromRun: vi.fn().mockResolvedValue({ pipeline_id: "source-pipe" }),
  deletePipeline: vi.fn().mockResolvedValue(undefined),
  renamePipeline: vi.fn().mockResolvedValue({ ok: true }),
  saveLibraryPipeline: vi.fn().mockResolvedValue({ id: "x", scope: "user" }),
}));
// The agentic profiles' API answers with the mock of `../../settings/api/settings` too.
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
// The run context's API answers with the mock of `../../settings/api/settings`.
vi.mock("../../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
// The pipeline context's API answers with the mock of `../api` above.
vi.mock("../api/pipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
// CORE-218: a cost cap saved for a run goes through `set_region_max_cost`.
vi.mock("../../run/api/commands", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  setRegionMaxCost: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../run/api/runs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRun: vi.fn().mockResolvedValue({ run_id: "r1" }),
}));
vi.mock("../api/libraryPipelines", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));

const mockSavePipeline = vi.mocked(savePipeline);
const mockSaveRunPipeline = vi.mocked(saveRunPipeline);
const mockDeletePipeline = vi.mocked(deletePipeline);
const mockRenamePipeline = vi.mocked(renamePipeline);
const mockFetchPipelines = vi.mocked(fetchPipelines);

function makePipeline(
  nodes: EditorNodeDef[] = [],
  edges: EdgeDef[] = [],
): EditorPipelineDef {
  return { name: "test", version: "1.0", variables: {}, nodes, edges };
}

function makeNode(overrides: Partial<EditorNodeDef> = {}): EditorNodeDef {
  return {
    id: "default",
    name: "Default",
    type: "agent",
    inputs: [{ name: "in" }],
    outputs: [{ name: "out" }],
    interactive: false,
    view: { x: 100, y: 100 },
    ...overrides,
  };
}

function seedTabWithPipeline(pipeline: EditorPipelineDef) {
  useEditStore.setState({
    openTabs: [
      {
        id: "test-tab",
        scope: "repo",
        pipeline,
        prompts: {},
        diagnostics: [],
        dirty: false,
        externalDirty: false,
      },
    ],
    activeTabId: "test-tab",
    selection: { kind: "none", id: null },
  });
}

function seedTab(id = "test-pipeline", dirty = true) {
  useEditStore.setState({
    openTabs: [
      {
        id,
        scope: "repo",
        pipeline: {
          name: "test",
          version: "1.0",
          variables: {},
          nodes: [],
          edges: [],
        },
        prompts: {},
        diagnostics: [],
        dirty,
        externalDirty: false,
      },
    ],
    activeTabId: id,
    selection: { kind: "none", id: null },
  });
}

beforeEach(() => {
  localStorage.clear();
  useEditStore.setState({
    pipelines: [],
    openTabs: [],
    activeTabId: null,
    selection: { kind: "none", id: null },
    tabSelections: {},
    lastSavedAt: {},
    history: {},
    singleTabMode: false,
    pendingSingleTab: null,
  });
  vi.clearAllMocks();
});

describe("addNode", () => {
  it("adds a node to the active pipeline", () => {
    seedTabWithPipeline(makePipeline());

    const node = makeNode({ id: "abc12345", name: "worker" });
    useEditStore.getState().addNode(node);

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.nodes).toHaveLength(1);
    expect(tab.pipeline.nodes[0].id).toBe("abc12345");
    expect(tab.pipeline.nodes[0].name).toBe("worker");
  });
});

describe("note reducers (#307 / ADR-0018)", () => {
  it("addNote appends an inert note and dirties the tab", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "hi", view: { x: 10, y: 20 } });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.notes).toHaveLength(1);
    expect(tab.pipeline.notes![0]).toEqual({ id: "n1", content: "hi", view: { x: 10, y: 20 } });
    expect(tab.dirty).toBe(true);
    // A note is never a node — it must not leak into pipeline.nodes.
    expect(tab.pipeline.nodes).toHaveLength(0);
  });

  it("addNote is copy-on-write (does not mutate the previous array)", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "a" });
    const first = useEditStore.getState().openTabs[0].pipeline.notes;
    useEditStore.getState().addNote({ id: "n2", content: "b" });
    const second = useEditStore.getState().openTabs[0].pipeline.notes;
    // New array reference each time — the undo snapshot's array stays frozen.
    expect(second).not.toBe(first);
    expect(first).toHaveLength(1);
    expect(second).toHaveLength(2);
  });

  it("updateNote edits content in place by id", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "before", view: { x: 0, y: 0 } });
    useEditStore.getState().updateNote("n1", { content: "after" });

    const note = useEditStore.getState().openTabs[0].pipeline.notes![0];
    expect(note.content).toBe("after");
    // Position untouched by a content edit.
    expect(note.view).toEqual({ x: 0, y: 0 });
  });

  it("moveNote sets a rounded position without touching content", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "keep", view: { x: 0, y: 0 } });
    useEditStore.getState().moveNote("n1", 12.7, 40.2);

    const note = useEditStore.getState().openTabs[0].pipeline.notes![0];
    expect(note.view).toEqual({ x: 13, y: 40 });
    expect(note.content).toBe("keep");
  });

  it("deleteNote removes the note and clears the selection", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "x" });
    useEditStore.getState().addNote({ id: "n2", content: "y" });
    useEditStore.setState({ selection: { kind: "note", id: null, noteId: "n1" } });

    useEditStore.getState().deleteNote("n1");

    const state = useEditStore.getState();
    expect(state.openTabs[0].pipeline.notes!.map((n) => n.id)).toEqual(["n2"]);
    expect(state.selection).toEqual({ kind: "none", id: null });
  });

  it("undo restores the note state before the last mutation (COW, ADR-0014)", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "original", view: { x: 0, y: 0 } });
    // A fresh content edit (distinct coalesce key window is irrelevant here — it
    // is a separate reducer call, so it records its own history entry).
    useEditStore.getState().updateNote("n1", { content: "edited" });
    expect(useEditStore.getState().openTabs[0].pipeline.notes![0].content).toBe("edited");

    useEditStore.getState().undo();
    expect(useEditStore.getState().openTabs[0].pipeline.notes![0].content).toBe("original");

    useEditStore.getState().undo();
    // Back before the note existed at all.
    expect(useEditStore.getState().openTabs[0].pipeline.notes ?? []).toHaveLength(0);
  });

  it("serializePipeline emits a top-level notes block (round-trip shape)", () => {
    seedTabWithPipeline(makePipeline());
    useEditStore.getState().addNote({ id: "n1", content: "remember", view: { x: 3, y: 4 } });
    const yaml = serializePipeline(useEditStore.getState().openTabs[0].pipeline);
    expect(yaml).toContain("notes:");
    expect(yaml).toContain("remember");
    // Not nested under a node.
    expect(yaml).toMatch(/\nnotes:/);
  });
});

describe("updateNodeViews — batched group-move position write (#232)", () => {
  function seedThree() {
    const a = makeNode({ id: "aaaa1111", name: "a", view: { x: 100, y: 100 } });
    const b = makeNode({ id: "bbbb2222", name: "b", view: { x: 200, y: 200 } });
    const c = makeNode({ id: "cccc3333", name: "c", view: { x: 300, y: 300 } });
    seedTabWithPipeline(makePipeline([a, b, c]));
  }

  it("writes new views for every moved node and leaves un-moved nodes untouched", () => {
    seedThree();

    useEditStore.getState().updateNodeViews([
      { id: "aaaa1111", x: 150, y: 160 },
      { id: "bbbb2222", x: 250, y: 260 },
    ]);

    const nodes = useEditStore.getState().openTabs[0].pipeline.nodes;
    expect(nodes.find((n) => n.id === "aaaa1111")!.view).toEqual({ x: 150, y: 160 });
    expect(nodes.find((n) => n.id === "bbbb2222")!.view).toEqual({ x: 250, y: 260 });
    // C was not in the update list — its original view must be preserved.
    expect(nodes.find((n) => n.id === "cccc3333")!.view).toEqual({ x: 300, y: 300 });
  });

  it("sets dirty:true after a non-empty move", () => {
    seedThree();
    expect(useEditStore.getState().openTabs[0].dirty).toBe(false);

    useEditStore.getState().updateNodeViews([{ id: "aaaa1111", x: 5, y: 6 }]);

    expect(useEditStore.getState().openTabs[0].dirty).toBe(true);
  });

  it("is a no-op on an empty array (does not dirty the tab)", () => {
    seedThree();
    expect(useEditStore.getState().openTabs[0].dirty).toBe(false);

    useEditStore.getState().updateNodeViews([]);

    expect(useEditStore.getState().openTabs[0].dirty).toBe(false);
  });

  it("rounds fractional input coordinates (matching the single-node drag)", () => {
    seedThree();

    useEditStore.getState().updateNodeViews([
      { id: "aaaa1111", x: 12.7, y: 34.2 },
      { id: "bbbb2222", x: -5.4, y: 99.5 },
    ]);

    const nodes = useEditStore.getState().openTabs[0].pipeline.nodes;
    expect(nodes.find((n) => n.id === "aaaa1111")!.view).toEqual({ x: 13, y: 34 });
    expect(nodes.find((n) => n.id === "bbbb2222")!.view).toEqual({ x: -5, y: 100 });
  });

  it("silently ignores unknown ids", () => {
    seedThree();

    useEditStore.getState().updateNodeViews([
      { id: "aaaa1111", x: 1, y: 2 },
      { id: "does-not-exist", x: 9, y: 9 },
    ]);

    const nodes = useEditStore.getState().openTabs[0].pipeline.nodes;
    expect(nodes).toHaveLength(3);
    expect(nodes.find((n) => n.id === "aaaa1111")!.view).toEqual({ x: 1, y: 2 });
  });

  it("a group move is layout-only (semantically equivalent to the pre-move pipeline)", () => {
    seedThree();
    const before = structuredClone(useEditStore.getState().openTabs[0].pipeline);

    useEditStore.getState().updateNodeViews([
      { id: "aaaa1111", x: 999, y: 888 },
      { id: "bbbb2222", x: 777, y: 666 },
      { id: "cccc3333", x: 555, y: 444 },
    ]);

    const after = useEditStore.getState().openTabs[0].pipeline;
    // Position is layout, not semantics: comparablePipelineObject strips `view`,
    // so the moved pipeline must not register as a library divergence (#168).
    expect(pipelinesEquivalent(before, after)).toBe(true);
  });
});

describe("addEdge auto-materializes a bounded loop region on a cycle (ADR-0011 / #166)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }

  it("materializes a bounded region over both members when a back-edge closes a two-node cycle", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    // Forward edge a -> b already exists; drawing b -> a closes the cycle.
    seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));

    useEditStore.getState().addEdge(edge("bbbb2222", "aaaa1111"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    const region = tab.pipeline.loops![0];
    expect(region.kind).toBe("bounded");
    expect(new Set(region.members)).toEqual(new Set(["aaaa1111", "bbbb2222"]));
  });

  it("creates no region for an acyclic edge", () => {
    const a = makeNode({ id: "aaaa1111", name: "first" });
    const b = makeNode({ id: "bbbb2222", name: "second" });
    seedTabWithPipeline(makePipeline([a, b]));

    useEditStore.getState().addEdge(edge("aaaa1111", "bbbb2222"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
  });

  it("materializes a single-member region for a self-edge", () => {
    const a = makeNode({ id: "aaaa1111", name: "self-looper" });
    seedTabWithPipeline(makePipeline([a]));

    useEditStore.getState().addEdge(edge("aaaa1111", "aaaa1111"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].members).toEqual(["aaaa1111"]);
    expect(tab.pipeline.loops![0].kind).toBe("bounded");
  });

  it("does not add a second region when a cycle's member set is already covered", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [a, b],
      [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    // The {a,b} cycle is already a named region.
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    // Draw a redundant edge among the same members (still the same SCC).
    useEditStore.getState().addEdge(edge("aaaa1111", "bbbb2222"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].id).toBe("review_loop");
  });

  it("uses a deterministic generated id matching the daemon's loop-<hash> form", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));

    useEditStore.getState().addEdge(edge("bbbb2222", "aaaa1111"));

    const tab = useEditStore.getState().openTabs[0];
    // Deterministic FNV-1a over the sorted members, matching the daemon's
    // `loop_region::generated_region_id` so the editor and engine agree on the
    // region id for the same member set.
    expect(tab.pipeline.loops![0].id).toBe("loop-aae2153b41ac0dfd");
    expect(tab.pipeline.loops![0].max_iter).toBe(5);
  });

  it("serializes the auto-materialized region into the loops: YAML block", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));

    useEditStore.getState().addEdge(edge("bbbb2222", "aaaa1111"));

    const yaml = serializePipeline(useEditStore.getState().openTabs[0].pipeline);
    expect(yaml).toContain("loops:");
    expect(yaml).toContain("id: loop-aae2153b41ac0dfd");
    expect(yaml).toContain("kind: bounded");
    expect(yaml).toContain("max_iter: 5");
    expect(yaml).toContain("aaaa1111");
    expect(yaml).toContain("bbbb2222");
  });

  it("draws no region over a cycle running through a legacy `loop` node (#396)", () => {
    // The lever that exposed #396: on a pre-ADR-0011 pipeline, drawing ANY edge
    // (even one unrelated to the loop) reconciled the whole graph and minted a
    // region over `loop`/`switch` control nodes — 4 members bounded at
    // DEFAULT_MAX_ITER, while the engine ran the loop node's own bound of 3. A dial
    // that lies is worse than no dial: those files go through `pdo migrate`, and
    // the daemon applies the identical carve-out at parse time.
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const lp = makeNode({
      id: "lpNODE001",
      name: "loop",
      // Not in the FE NodeType union (no canvas editor for it), but the daemon
      // still serves such YAML.
      type: "loop" as unknown as EditorNodeDef["type"],
      max_iter: 3,
    });
    // impl -> rev -> loop, plus loop -> impl already closing the cycle.
    seedTabWithPipeline(
      makePipeline(
        [a, b, lp],
        [edge("aaaa1111", "bbbb2222"), edge("lpNODE001", "aaaa1111")],
      ),
    );

    useEditStore.getState().addEdge(edge("bbbb2222", "lpNODE001"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
  });

  it("captures every member of a three-node cycle, ordered by node position", () => {
    const a = makeNode({ id: "aaaa1111", name: "a" });
    const b = makeNode({ id: "bbbb2222", name: "b" });
    const c = makeNode({ id: "cccc3333", name: "c" });
    // a -> b -> c already wired; closing c -> a forms a 3-node SCC.
    seedTabWithPipeline(
      makePipeline([a, b, c], [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "cccc3333")]),
    );

    useEditStore.getState().addEdge(edge("cccc3333", "aaaa1111"));

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    // Ordered by node position (nodes array order), for deterministic YAML.
    expect(tab.pipeline.loops![0].members).toEqual([
      "aaaa1111",
      "bbbb2222",
      "cccc3333",
    ]);
  });
});

describe("deleteEdge removes a region whose last cycle it destroys (ADR-0011 / #150)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }

  it("removes the loops: entry when the deleted edge was the region's last cycle", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [a, b],
      [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    // Edge 1 (b -> a) is the only back-edge: deleting it removes the last cycle.
    useEditStore.getState().deleteEdge(1);

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    // The destroyed region's entry, bound, and iteration state go with it.
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
  });

  it("keeps the region when the deleted edge is not its last cycle", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const c = makeNode({ id: "cccc3333", name: "mid" });
    // Two cycles close {a,b,c}: b -> a (edge 2) and c -> a (edge 4).
    const pipeline = makePipeline(
      [a, b, c],
      [
        edge("aaaa1111", "bbbb2222"), // 0
        edge("bbbb2222", "cccc3333"), // 1
        edge("bbbb2222", "aaaa1111"), // 2 back-edge A
        edge("cccc3333", "aaaa1111"), // 3 back-edge B
      ],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222", "cccc3333"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    // Delete back-edge A (index 2); a -> b -> c -> a still closes the region.
    useEditStore.getState().deleteEdge(2);

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].id).toBe("review_loop");
  });
});

describe("deleteEdge selection handling (#339)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }

  it("clears the selection by default (canvas behavior unchanged)", () => {
    const a = makeNode({ id: "aaaa1111" });
    const b = makeNode({ id: "bbbb2222" });
    seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));
    useEditStore.setState({ selection: { kind: "node", id: "bbbb2222" } });

    useEditStore.getState().deleteEdge(0);

    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
  });

  it("keepSelection:true preserves the current node selection", () => {
    const a = makeNode({ id: "aaaa1111" });
    const b = makeNode({ id: "bbbb2222" });
    seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));
    useEditStore.setState({ selection: { kind: "node", id: "bbbb2222" } });

    useEditStore.getState().deleteEdge(0, { keepSelection: true });

    expect(useEditStore.getState().openTabs[0].pipeline.edges).toHaveLength(0);
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "bbbb2222" });
  });

  it("keepSelection still prunes the loops: entry of a destroyed region", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [a, b],
      [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);
    useEditStore.setState({ selection: { kind: "node", id: "aaaa1111" } });

    useEditStore.getState().deleteEdge(1, { keepSelection: true });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "aaaa1111" });
  });
});

describe("deleteEdge takes the edge's labels with it (#845)", () => {
  function edge(s: string, t: string, over: Partial<EdgeDef> = {}): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" }, ...over };
  }

  it("leaves no label position behind, and does not hand them to the next edge", () => {
    // The label positions live ON the edge, so deleting it deletes them. What
    // this guards is the index-keyed alternative: edges are addressed by their
    // position in the array, and a side-table of positions would survive the
    // deletion and re-attach to whatever edge slid into the slot.
    const a = makeNode({ id: "aaaa1111" });
    const b = makeNode({ id: "bbbb2222" });
    const c = makeNode({ id: "cccc3333" });
    seedTabWithPipeline(
      makePipeline(
        [a, b, c],
        [
          edge("aaaa1111", "bbbb2222", {
            show_output_labels: true,
            output_label_pos: { out: { x: 10, y: 20 } },
            condition_label_pos: { x: 30, y: 40 },
            below_nodes: true,
          }),
          edge("bbbb2222", "cccc3333"),
        ],
      ),
    );

    useEditStore.getState().deleteEdge(0);

    const edges = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(edges).toHaveLength(1);
    expect(edges[0].source.node).toBe("bbbb2222");
    expect(edges[0].output_label_pos).toBeUndefined();
    expect(edges[0].condition_label_pos).toBeUndefined();
    expect(edges[0].show_output_labels).toBeUndefined();
    expect(edges[0].below_nodes).toBeUndefined();
  });
});

describe("deleteNode reconciles loop regions (ADR-0011 / #173)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }

  it("destroys an orphaned bounded region when a member node is deleted (no ghost id persists)", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [a, b],
      [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    // Deleting `rev` also drops the rev -> impl back-edge: the region no longer
    // closes a cycle, so it is destroyed rather than left as an orphan whose
    // `members` still names the deleted node.
    useEditStore.getState().deleteNode("bbbb2222");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.nodes.map((n) => n.id)).toEqual(["aaaa1111"]);
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
    expect(tab.dirty).toBe(true);
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
  });

  it("prunes the deleted member from a surviving region's members (no ghost id)", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const c = makeNode({ id: "cccc3333", name: "mid" });
    // Two cycles close {a,b,c}: b -> a AND c -> a.
    const pipeline = makePipeline(
      [a, b, c],
      [
        edge("aaaa1111", "bbbb2222"), // a -> b
        edge("bbbb2222", "aaaa1111"), // b -> a  (cycle 1)
        edge("aaaa1111", "cccc3333"), // a -> c
        edge("cccc3333", "aaaa1111"), // c -> a  (cycle 2)
      ],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222", "cccc3333"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    // Deleting `mid` removes a->c / c->a, but a<->b still closes the region: it
    // survives with `mid` pruned from `members`.
    useEditStore.getState().deleteNode("cccc3333");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].members).toEqual(["aaaa1111", "bbbb2222"]);
  });

  it("leaves a region intact when a non-member node is deleted", () => {
    const start = makeNode({ id: "ssss0000", name: "start", type: "start" });
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [start, a, b],
      [edge("ssss0000", "aaaa1111"), edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    useEditStore.getState().deleteNode("ssss0000");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].members).toEqual(["aaaa1111", "bbbb2222"]);
  });
});

describe("updateRegion edits a region's max_iter (ADR-0011 / #150)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }

  it("round-trips a new max_iter into the loops: entry", () => {
    const a = makeNode({ id: "aaaa1111", name: "impl" });
    const b = makeNode({ id: "bbbb2222", name: "rev" });
    const pipeline = makePipeline(
      [a, b],
      [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
    );
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    useEditStore.getState().updateRegion("review_loop", { max_iter: 7 });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops![0].max_iter).toBe(7);
    expect(tab.dirty).toBe(true);
    // The edit is serialized back into the loops: block.
    expect(serializePipeline(tab.pipeline)).toContain("max_iter: 7");
  });

  it("leaves other regions untouched", () => {
    const pipeline = makePipeline([], []);
    pipeline.loops = [
      { id: "loop-a", kind: "bounded", members: ["x"], max_iter: 2 },
      { id: "loop-b", kind: "bounded", members: ["y"], max_iter: 4 },
    ];
    seedTabWithPipeline(pipeline);

    useEditStore.getState().updateRegion("loop-b", { max_iter: 9 });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops!.find((r) => r.id === "loop-a")!.max_iter).toBe(2);
    expect(tab.pipeline.loops!.find((r) => r.id === "loop-b")!.max_iter).toBe(9);
  });
});

describe("edge selection (ADR-0011 edge detail panel, #147)", () => {
  it("selects an edge by index", () => {
    useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 2 });
    const sel = useEditStore.getState().selection;
    expect(sel.kind).toBe("edge");
    expect(sel.edgeIndex).toBe(2);
  });

  it("clearing selection back to none drops the edge index", () => {
    useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });
    useEditStore.getState().setSelection({ kind: "none", id: null });
    expect(useEditStore.getState().selection.kind).toBe("none");
    expect(useEditStore.getState().selection.edgeIndex).toBeUndefined();
  });
});

describe("start/end markers are structural (#684)", () => {
  function markerPipeline(): EditorPipelineDef {
    const start = makeNode({ id: "start", name: "Start", type: "start", inputs: [],
      outputs: [{ name: "user_prompt" }] });
    const worker = makeNode({ id: "work1234", name: "worker" });
    const end = makeNode({ id: "end", name: "End", type: "end", outputs: [],
      inputs: [{ name: "result" }] });
    const edges: EdgeDef[] = [
      { source: { node: "start", port: "user_prompt" }, target: { node: "work1234", port: "in" } },
      { source: { node: "work1234", port: "out" }, target: { node: "end", port: "result" } },
    ];
    return makePipeline([start, worker, end], edges);
  }

  it.each(["start", "end"])("deleteNode('%s') is a no-op that keeps the tab clean", (id) => {
    seedTabWithPipeline(markerPipeline());
    useEditStore.getState().setSelection({ kind: "node", id });

    useEditStore.getState().deleteNode(id);

    const state = useEditStore.getState();
    const tab = state.openTabs[0];
    expect(tab.pipeline.nodes.map((n) => n.id)).toEqual(["start", "work1234", "end"]);
    expect(tab.pipeline.edges).toHaveLength(2);
    expect(tab.dirty).toBe(false);
    expect(state.selection).toEqual({ kind: "node", id });
    expect(state.history["test-tab"]?.past ?? []).toHaveLength(0);
  });

  it.each(["start", "end"])("duplicateNode('%s') is a no-op that keeps the tab clean", (id) => {
    seedTabWithPipeline(markerPipeline());

    useEditStore.getState().duplicateNode(id);

    const state = useEditStore.getState();
    const tab = state.openTabs[0];
    expect(tab.pipeline.nodes).toHaveLength(3);
    expect(tab.dirty).toBe(false);
    expect(state.history["test-tab"]?.past ?? []).toHaveLength(0);
  });

  it("still deletes and duplicates ordinary nodes", () => {
    seedTabWithPipeline(markerPipeline());
    useEditStore.getState().duplicateNode("work1234");
    expect(useEditStore.getState().openTabs[0].pipeline.nodes).toHaveLength(4);
    useEditStore.getState().deleteNode("work1234");
    expect(useEditStore.getState().openTabs[0].pipeline.nodes.map((n) => n.id))
      .not.toContain("work1234");
  });
});

describe("duplicateNode", () => {
  it("generates a new id different from the original", () => {
    const original = makeNode({ id: "orig1234", name: "my-node" });
    seedTabWithPipeline(makePipeline([original]));

    useEditStore.getState().duplicateNode("orig1234");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.nodes).toHaveLength(2);
    const dup = tab.pipeline.nodes[1];
    expect(dup.id).not.toBe("orig1234");
    expect(dup.id).toHaveLength(8);
    expect(dup.name).toBe("my-node copy");
  });

  it("generates unique ids across multiple duplications", () => {
    const original = makeNode({ id: "orig1234", name: "worker" });
    seedTabWithPipeline(makePipeline([original]));

    useEditStore.getState().duplicateNode("orig1234");
    useEditStore.getState().duplicateNode("orig1234");

    const tab = useEditStore.getState().openTabs[0];
    const ids = tab.pipeline.nodes.map((n) => n.id);
    const uniqueIds = new Set(ids);
    expect(uniqueIds.size).toBe(3);
  });

  it("keeps output instructions on the duplicated node", () => {
    const original = makeNode({
      id: "orig1234",
      outputs: [{
        name: "review",
        instructions: "Return a concise verdict.",
      }],
    });
    seedTabWithPipeline(makePipeline([original]));

    useEditStore.getState().duplicateNode("orig1234");

    expect(useEditStore.getState().openTabs[0].pipeline.nodes[1].outputs[0].instructions)
      .toBe("Return a concise verdict.");
  });
});

describe("updateNode with name", () => {
  it("updates node name without affecting edges", () => {
    const nodeA = makeNode({ id: "aaaaaaaa", name: "Alpha" });
    const nodeB = makeNode({ id: "bbbbbbbb", name: "Beta" });
    const edge: EdgeDef = {
      source: { node: "aaaaaaaa", port: "out" },
      target: { node: "bbbbbbbb", port: "in" },
    };
    seedTabWithPipeline(makePipeline([nodeA, nodeB], [edge]));

    useEditStore.getState().updateNode("aaaaaaaa", { name: "Renamed" });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.nodes[0].name).toBe("Renamed");
    expect(tab.pipeline.edges[0].source.node).toBe("aaaaaaaa");
    expect(tab.pipeline.edges[0].target).toEqual({ node: "bbbbbbbb", port: "in" });
  });

  it("does not cascade name changes to edges", () => {
    const node = makeNode({ id: "cccccccc", name: "Original" });
    const edge: EdgeDef = {
      source: { node: "cccccccc", port: "out" },
      target: { node: "end", port: "result" },
      reason: "done",
    };
    seedTabWithPipeline(makePipeline([node], [edge]));

    useEditStore.getState().updateNode("cccccccc", { name: "New Name" });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges[0].source.node).toBe("cccccccc");
  });
});

describe("editStore.save", () => {
  it("resolves with dirty === false after successful save", async () => {
    seedTab("p1", true);
    expect(useEditStore.getState().openTabs[0].dirty).toBe(true);

    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.dirty).toBe(false);
  });

  it("sets lastSavedAt timestamp on successful save", async () => {
    seedTab("p1", true);
    const before = Date.now();

    await useEditStore.getState().save("p1");

    const ts = useEditStore.getState().lastSavedAt["p1"];
    expect(ts).toBeGreaterThanOrEqual(before);
    expect(ts).toBeLessThanOrEqual(Date.now());
  });

  it("does not set lastSavedAt when save fails", async () => {
    seedTab("p1", true);
    mockSavePipeline.mockImplementationOnce(() => Promise.reject(new Error("fail")));

    await useEditStore.getState().save("p1");

    expect(useEditStore.getState().lastSavedAt["p1"]).toBeUndefined();
  });
});

describe("editStore.save re-reads the lint (CORE-88, CORE-241)", () => {
  const mockFetchPipeline = vi.mocked(fetchPipeline);
  const mockFetchRunPipeline = vi.mocked(fetchRunPipeline);
  const detail = (diagnostics: string[]) => ({
    scope: "repo",
    pipeline: makePipeline(),
    prompts: {},
    diagnostics,
  });

  function seedWithDiagnostics(diagnostics: string[], runId?: string) {
    seedTab("p1", true);
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) => ({ ...t, diagnostics, runId })),
    }));
  }

  it("re-reads the diagnostics once the file the lint was about is saved", async () => {
    seedWithDiagnostics(["edge 'a.x -> b.x': source port 'x' not found on node 'a'"]);
    mockFetchPipeline.mockResolvedValueOnce(detail([]) as never);

    await useEditStore.getState().save("p1");

    expect(mockFetchPipeline).toHaveBeenCalledWith("p1", "repo");
    expect(useEditStore.getState().openTabs[0].diagnostics).toEqual([]);
  });

  it("does the same for a run tab", async () => {
    seedWithDiagnostics(["stale"], "run-1");
    mockFetchRunPipeline.mockResolvedValueOnce(detail([]) as never);

    await useEditStore.getState().save("p1");

    expect(mockFetchRunPipeline).toHaveBeenCalledWith("run-1");
    expect(useEditStore.getState().openTabs[0].diagnostics).toEqual([]);
  });

  it("shows the lint a save brings, on a tab that had none (CORE-241)", async () => {
    // The Start edge deleted, then Save: the banner must say the Run would
    // start nothing, without a reload.
    seedTab("p1", true);
    const startLeadsNowhere =
      "Start is connected to no node, and no node starts on its own, so a Run of this pipeline would start nothing: draw an edge from Start to the node that should run first";
    mockFetchPipeline.mockResolvedValueOnce(detail([startLeadsNowhere]) as never);

    await useEditStore.getState().save("p1");

    expect(mockFetchPipeline).toHaveBeenCalledWith("p1", "repo");
    expect(useEditStore.getState().openTabs[0].diagnostics).toEqual([startLeadsNowhere]);
  });

  it("keeps the lint when the re-read fails", async () => {
    seedWithDiagnostics(["kept"]);
    mockFetchPipeline.mockRejectedValueOnce(new Error("offline"));

    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.diagnostics).toEqual(["kept"]);
    expect(tab.dirty).toBe(false);
    expect(tab.saveError).toBeUndefined();
  });
});

describe("serializePipeline (via save) emits structural node fields", () => {
  // A regular node carries no node-level `max_iter` — the region model keeps the
  // bound on the `loops:` block (ADR-0011). So an ordinary node must serialize
  // clean, with no stray `max_iter` key.
  it("does not emit max_iter for a node without one", async () => {
    const docNode = makeNode({ id: "doc1", type: "agent" });
    seedTabWithPipeline(makePipeline([docNode]));

    await useEditStore.getState().save("test-tab");

    const yaml = mockSavePipeline.mock.calls[0][1];
    expect(yaml).not.toMatch(/max_iter/);
  });

  // #352 regression: a legacy `type: loop` node still carries a node-level
  // `max_iter` the daemon validates (`pipeline.rs` `NodeType::Loop`). The loader
  // hydrates it, so the serializer MUST round-trip it — otherwise the save is
  // rejected ("loop node '<id>' must declare 'max_iter'") and nothing persists.
  // `type: "loop"` is a legacy value no longer in the `NodeType` union, hence the
  // cast; the fix keys off the presence of `max_iter`, not the type string.
  it("round-trips a legacy type:loop node's max_iter (#352)", async () => {
    const loopNode: EditorNodeDef = {
      ...makeNode({ id: "qdtXejYS", name: "loop" }),
      type: "loop" as unknown as EditorNodeDef["type"],
      max_iter: 3,
      inputs: [
        { name: "in" },
        { name: "break" },
      ],
      outputs: [
        { name: "body" },
        { name: "done" },
      ],
    };
    seedTabWithPipeline(makePipeline([loopNode]));

    await useEditStore.getState().save("test-tab");

    const yaml = mockSavePipeline.mock.calls[0][1];
    expect(yaml).toMatch(/max_iter: 3/);
  });

  // A `$var` bound must survive verbatim (max_iter can be a variable reference,
  // like the region model — see EditorNodeDef.max_iter: number | string).
  it("round-trips a legacy loop node's $var max_iter verbatim (#352)", async () => {
    const loopNode: EditorNodeDef = {
      ...makeNode({ id: "spinner", name: "loop" }),
      type: "loop" as unknown as EditorNodeDef["type"],
      max_iter: "$rounds",
      inputs: [
        { name: "in" },
        { name: "break" },
      ],
      outputs: [
        { name: "body" },
        { name: "done" },
      ],
    };
    seedTabWithPipeline(makePipeline([loopNode]));

    await useEditStore.getState().save("test-tab");

    const yaml = mockSavePipeline.mock.calls[0][1];
    expect(yaml).toMatch(/max_iter: \$rounds/);
  });

  // #424: the strongest test of the whole registration chain — it drives the real
  // path (updateNode's generic spread → pipelineToYamlObject → the save payload)
  // rather than asserting on a fixture. The asymmetry it protects against: reads
  // are opaque (a generic spread), WRITES are enumerated, so a field appears to
  // work perfectly in the UI and dies at the serializer boundary. That is exactly
  // how `EdgeDef.repeated` is lost today.
  it("round-trips a per-node effort set through updateNode (#424)", async () => {
    seedTabWithPipeline(makePipeline([makeNode({ id: "impl", name: "implementer" })]));

    useEditStore.getState().updateNode("impl", { effort: "low", model: "opus" });
    expect(
      useEditStore.getState().openTabs[0].pipeline.nodes[0].effort,
    ).toBe("low");

    await useEditStore.getState().save("test-tab");

    const yaml = mockSavePipeline.mock.calls[0][1];
    expect(yaml).toMatch(/effort: low/);
    expect(yaml).toMatch(/model: opus/);
  });

  it("emits no effort key after resetting it to null (#424)", async () => {
    seedTabWithPipeline(
      makePipeline([makeNode({ id: "impl", name: "implementer", effort: "high" })]),
    );

    useEditStore.getState().updateNode("impl", { effort: null });
    await useEditStore.getState().save("test-tab");

    expect(mockSavePipeline.mock.calls[0][1]).not.toMatch(/effort:/);
  });

  // ForEach-node `over` serialization and `over`-reset-on-edge-delete tests were
  // removed with the ForEach node type (#151): a collection's `over` driver now
  // lives on the `loops:` region, not on any node.
});

describe("save error storage", () => {
  it("stores a structured save error on the tab when save fails", async () => {
    seedTab("p1", true);
    mockSavePipeline.mockImplementationOnce(() =>
      Promise.reject(new ApiError("invalid YAML: missing field 'name'", { line: 42 })),
    );

    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.saveError).toBeDefined();
    expect(tab?.saveError?.message).toBe("invalid YAML: missing field 'name'");
    expect(tab?.saveError?.line).toBe(42);
  });

  it("keeps dirty flag true when save fails", async () => {
    seedTab("p1", true);
    mockSavePipeline.mockImplementationOnce(() =>
      Promise.reject(new ApiError("fail")),
    );

    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.dirty).toBe(true);
  });

  it("clears save error on successful save", async () => {
    seedTab("p1", true);
    mockSavePipeline.mockImplementationOnce(() =>
      Promise.reject(new ApiError("fail")),
    );
    await useEditStore.getState().save("p1");
    expect(useEditStore.getState().openTabs[0].saveError).toBeDefined();

    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) => (t.id === "p1" ? { ...t, dirty: true } : t)),
    }));
    mockSavePipeline.mockImplementationOnce(() => Promise.resolve({ ok: true }));
    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.saveError).toBeUndefined();
  });

  it("clearSaveError removes the error from the tab", () => {
    seedTab("p1", true);
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) =>
        t.id === "p1" ? { ...t, saveError: { message: "fail", line: 1 } } : t,
      ),
    }));

    useEditStore.getState().clearSaveError("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.saveError).toBeUndefined();
  });

  it("stores error without line when line is not present", async () => {
    seedTab("p1", true);
    mockSavePipeline.mockImplementationOnce(() =>
      Promise.reject(new ApiError("write failed: permission denied")),
    );

    await useEditStore.getState().save("p1");

    const tab = useEditStore.getState().openTabs.find((t) => t.id === "p1");
    expect(tab?.saveError).toBeDefined();
    expect(tab?.saveError?.message).toBe("write failed: permission denied");
    expect(tab?.saveError?.line).toBeUndefined();
  });

  it("silently closes a run-scoped tab when the daemon returns 404", async () => {
    const tabId = "__run__archived-run-id";
    useEditStore.setState({
      openTabs: [
        {
          id: tabId,
          scope: "run",
          pipeline: { name: "test", version: "1.0", variables: {}, nodes: [], edges: [] },
          prompts: {},
          diagnostics: [],
          dirty: true,
          externalDirty: false,
          runId: "archived-run-id",
        },
      ],
      activeTabId: tabId,
      selection: { kind: "none", id: null },
      lastSavedAt: { [tabId]: 123 },
    });
    mockSaveRunPipeline.mockImplementationOnce(() =>
      Promise.reject(
        new ApiError("PUT /runs/archived-run-id/pipeline failed: 404", { status: 404 }),
      ),
    );

    await useEditStore.getState().save(tabId);

    const state = useEditStore.getState();
    expect(state.openTabs.find((t) => t.id === tabId)).toBeUndefined();
    expect(state.activeTabId).toBeNull();
    expect(state.lastSavedAt[tabId]).toBeUndefined();
  });

  it("still surfaces non-404 errors for run-scoped tabs", async () => {
    const tabId = "__run__live-run-id";
    useEditStore.setState({
      openTabs: [
        {
          id: tabId,
          scope: "run",
          pipeline: { name: "test", version: "1.0", variables: {}, nodes: [], edges: [] },
          prompts: {},
          diagnostics: [],
          dirty: true,
          externalDirty: false,
          runId: "live-run-id",
        },
      ],
      activeTabId: tabId,
      selection: { kind: "none", id: null },
      lastSavedAt: {},
    });
    mockSaveRunPipeline.mockImplementationOnce(() =>
      Promise.reject(new ApiError("boom", { status: 500 })),
    );

    await useEditStore.getState().save(tabId);

    const tab = useEditStore.getState().openTabs.find((t) => t.id === tabId);
    expect(tab).toBeDefined();
    expect(tab?.saveError?.message).toBe("boom");
  });
});

describe("#315 archived run tab (read-only, ADR-0020)", () => {
  // F1: after #315 the backend serves `/pipeline` for archived runs (no longer
  // 404), so `openRunPipeline` opens a normal run tab — the same code path as a
  // live run. The tab is clean (nothing to save) and becomes the read-only
  // canvas the user clicks into.
  it("openRunPipeline opens a clean run tab when the archived pipeline resolves", async () => {
    await useEditStore.getState().openRunPipeline("arch-1");

    const state = useEditStore.getState();
    const tab = state.openTabs.find((t) => t.id === "__run__arch-1");
    expect(tab).toBeDefined();
    expect(tab?.scope).toBe("run");
    expect(tab?.runId).toBe("arch-1");
    expect(tab?.dirty).toBe(false);
    expect(state.activeTabId).toBe("__run__arch-1");
  });
});

// CORE-706: a Run slow to open must not take the center back.
describe("a Run still opening when the user opens something else", () => {
  let answer: () => void;

  beforeEach(async () => {
    const detail = await fetchRunPipeline("r1");
    vi.mocked(fetchRunPipeline).mockReturnValueOnce(new Promise((resolve) => (answer = () => resolve(detail))));
    seedTab("open", false);
  });

  const store = () => useEditStore.getState();
  it.each<[string, string | null, () => unknown]>([
    ["a pipeline", "pipe-x", () => store().openPipeline("pipe-x")],
    ["a pipeline already open", "open", () => store().openPipeline("open")],
    ["another Run", "__run__r2", () => store().openRunPipeline("r2")],
    ["a tab of the bar", "open", () => store().setActiveTab("open")],
    ["the home", null, () => store().leaveTabs()],
  ])("leaves the center to %s", async (_what, shown, gesture) => {
    const opening = store().openRunPipeline("r1");
    await gesture();
    answer();
    await opening;
    expect(store().activeTabId).toBe(shown);
    expect(store().openTabs.some((t) => t.runId === "r1")).toBe(false);
  });

  it("opens it when it is the last one asked for", async () => {
    const opening = store().openRunPipeline("r1");
    await store().openPipeline("pipe-x");
    await store().openRunPipeline("r1");
    answer();
    await opening;
    expect(store().activeTabId).toBe("__run__r1");
    expect(store().openTabs.filter((t) => t.runId === "r1")).toHaveLength(1);
  });

  it("waits until its caller is ready", async () => {
    let ready!: () => void;
    const opening = store().openRunPipeline("r1", new Promise((resolve) => (ready = resolve)));
    answer();
    await new Promise((resolve) => setTimeout(resolve));
    expect(store().activeTabId).toBe("open");
    ready();
    await opening;
    expect(store().activeTabId).toBe("__run__r1");
  });
});

// CORE-706: nor must a pipeline.
describe("a pipeline still opening when the user opens something else", () => {
  let answer: () => void;

  beforeEach(async () => {
    const detail = await fetchPipeline("slow");
    vi.mocked(fetchPipeline).mockReturnValueOnce(new Promise((resolve) => (answer = () => resolve(detail))));
    seedTab("open", false);
  });
  afterEach(() => useMountedPages.getState().reset());

  const store = () => useEditStore.getState();
  const page = { name: "page" } as ListedPageMount;
  it.each<[string, string | null, () => unknown]>([
    ["another pipeline", "pipe-x", () => store().openPipeline("pipe-x")],
    ["a Run", "__run__r2", () => store().openRunPipeline("r2")],
    ["the tab already in front", "open", () => store().setActiveTab("open")],
    ["the home", null, () => store().leaveTabs()],
    ["a mounted page", "open", () => useMountedPages.getState().openPage(page)],
  ])("leaves the center to %s", async (_what, shown, gesture) => {
    const opening = store().openPipeline("slow");
    await gesture();
    answer();
    await opening;
    expect(store().activeTabId).toBe(shown);
    expect(store().openTabs.some((t) => t.id === "slow")).toBe(false);
  });

  it("opens over the mounted page it was asked for from, unless that page is asked for again", async () => {
    useMountedPages.getState().openPage(page);
    const opening = store().openPipeline("slow");
    answer();
    await opening;
    expect(store().activeTabId).toBe("slow");

    const again = store().openPipeline("pipe-x");
    useMountedPages.getState().showPage("page");
    await again;
    expect(store().activeTabId).toBe("slow");
  });
});

describe("the tab in front asked for again", () => {
  it.each<[string, () => unknown]>([
    ["its tab", () => useEditStore.getState().setActiveTab("open")],
    ["its row", () => useEditStore.getState().openPipeline("open")],
  ])("is told, its selection kept (%s)", async (_how, gesture) => {
    seedTab("open", false);
    const { frontAsked, selection } = useEditStore.getState();
    await gesture();
    expect(useEditStore.getState().frontAsked).toBe(frontAsked + 1);
    expect(useEditStore.getState().selection).toBe(selection);
    await useEditStore.getState().openPipeline("pipe-x");
    useEditStore.getState().setActiveTab("open");
    expect(useEditStore.getState().frontAsked).toBe(frontAsked + 1);
  });
});

describe("mutations set dirty without auto-saving", () => {
  it("addNode sets dirty but does not trigger save", async () => {
    seedTab("p1", false);

    useEditStore.getState().addNode({
      id: "new-node",
      name: null,
      type: "agent",
      inputs: [],
      outputs: [],
      interactive: false,
    });

    expect(useEditStore.getState().openTabs[0].dirty).toBe(true);

    await new Promise((r) => setTimeout(r, 2000));
    expect(mockSavePipeline).not.toHaveBeenCalled();
  });
});

const mockFetchPipeline = vi.mocked(fetchPipeline);

const EXTERNAL_PIPELINE: EditorPipelineDef = {
  name: "externally-modified",
  version: "2.0",
  variables: {},
  nodes: [makeNode({ id: "ext-node", name: "External" })],
  edges: [],
};

describe("reloadPipeline", () => {
  it("silently re-renders when tab is NOT dirty", async () => {
    seedTab("my-pipe", false);

    mockFetchPipeline.mockResolvedValueOnce({
      id: "my-pipe",
      scope: "repo",
      path: "/test/my-pipe.yaml",
      yaml: "",
      pipeline: EXTERNAL_PIPELINE,
      prompts: { "ext-node": "external prompt" },
      diagnostics: [],
    });

    await useEditStore.getState().reloadPipeline("my-pipe");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.name).toBe("externally-modified");
    expect(tab.dirty).toBe(false);
    expect(tab.externalDirty).toBe(true);
  });

  it("keeps unsaved work as it is", async () => {
    seedTab("my-pipe", true);

    await useEditStore.getState().reloadPipeline("my-pipe");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.name).toBe("test");
    expect(tab.dirty).toBe(true);
    expect(mockFetchPipeline).not.toHaveBeenCalled();
  });

  it("leaves a tab with a shared draft to the draft (ADR-0088)", async () => {
    seedTab("my-pipe", false);
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) => ({ ...t, draft: { ...INITIAL_DRAFT_STATE, synced: true, canWrite: true } })),
    }));

    await useEditStore.getState().reloadPipeline("my-pipe");

    expect(mockFetchPipeline).not.toHaveBeenCalled();
    expect(useEditStore.getState().openTabs[0].pipeline.name).toBe("test");
  });

  // FP of CORE-227 (HP-01): deleting the open pipeline closes its tab, then the
  // daemon's `pipeline_changed` reloaded it anyway, a `404` in the console for
  // a file nobody shows. No tab, nothing to reload.
  it("reads nothing for a pipeline no tab shows", async () => {
    seedTab("my-pipe", false);

    await useEditStore.getState().reloadPipeline("deleted-pipe");

    expect(mockFetchPipeline).not.toHaveBeenCalled();
  });
});
describe("createCollectionRegion (#151 / #269)", () => {
  it("creates a collection region with a minted id, over and members, and marks dirty", () => {
    const a = makeNode({ id: "aaaa1111", name: "worker" });
    seedTabWithPipeline(makePipeline([a]));

    useEditStore.getState().createCollectionRegion(["aaaa1111"], "items");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    const region = tab.pipeline.loops![0];
    expect(region.id).toBe(generatedRegionId(["aaaa1111"]));
    expect(region.kind).toBe("collection");
    expect(region.members).toEqual(["aaaa1111"]);
    expect(region.over).toBe("items");
    expect(tab.dirty).toBe(true);
  });

  it("no-ops (no region, not dirty) when a member already belongs to a region", () => {
    const a = makeNode({ id: "aaaa1111" });
    const b = makeNode({ id: "bbbb2222" });
    const pipeline = makePipeline([a, b]);
    pipeline.loops = [
      { id: "review_loop", kind: "bounded", members: ["aaaa1111"], max_iter: 3 },
    ];
    seedTabWithPipeline(pipeline);

    useEditStore.getState().createCollectionRegion(["aaaa1111", "bbbb2222"], "items");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops).toHaveLength(1);
    expect(tab.pipeline.loops![0].id).toBe("review_loop");
    expect(tab.dirty).toBe(false);
  });

  it("no-ops on an empty member set", () => {
    seedTabWithPipeline(makePipeline([makeNode({ id: "aaaa1111" })]));

    useEditStore.getState().createCollectionRegion([], "items");

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.loops ?? []).toHaveLength(0);
    expect(tab.dirty).toBe(false);
  });

  it("is undoable (ADR-0014)", () => {
    const a = makeNode({ id: "aaaa1111" });
    seedTabWithPipeline(makePipeline([a]));

    useEditStore.getState().createCollectionRegion(["aaaa1111"], "items");
    expect(useEditStore.getState().openTabs[0].pipeline.loops).toHaveLength(1);

    useEditStore.getState().undo();
    expect(useEditStore.getState().openTabs[0].pipeline.loops ?? []).toHaveLength(0);
  });
});

describe("updateNode propagates port changes to edges", () => {
  it("renames edge source port when an output port is renamed", () => {
    const nodeA = makeNode({
      id: "aaaaaaaa",
      outputs: [{ name: "screenshots" }],
    });
    const nodeB = makeNode({ id: "bbbbbbbb" });
    const edge: EdgeDef = {
      source: { node: "aaaaaaaa", port: "screenshots" },
      target: { node: "bbbbbbbb", port: "in" },
    };
    seedTabWithPipeline(makePipeline([nodeA, nodeB], [edge]));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [{ name: "screen" }],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    expect(tab.pipeline.edges[0].source.port).toBe("screen");
    expect(tab.pipeline.edges[0].target).toEqual({ node: "bbbbbbbb", port: "in" });
  });

  // CORE-88: an emergent input is named after the output it carries, so the
  // rename reaches the downstream input too — on every edge carrying it.
  it("renames the downstream input with the output it carries, on every edge", () => {
    const designer = makeNode({ id: "aaaaaaaa", outputs: [{ name: "spec" }, { name: "verdict" }] });
    const builder = makeNode({ id: "bbbbbbbb", inputs: [] });
    const reviewer = makeNode({ id: "cccccccc", inputs: [] });
    const edges: EdgeDef[] = [
      { source: { node: "aaaaaaaa", port: "spec" }, target: { node: "bbbbbbbb", port: "spec" } },
      { source: { node: "aaaaaaaa", port: "spec" }, target: { node: "cccccccc", port: "spec" } },
      { source: { node: "aaaaaaaa", port: "verdict" }, target: { node: "cccccccc", port: "verdict" } },
    ];
    seedTabWithPipeline(makePipeline([designer, builder, reviewer], edges));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [{ name: "spec-v2" }, { name: "verdict" }],
    });

    const kept = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(kept.map(({ source, target }) => ({ source, target }))).toEqual([
      { source: { node: "aaaaaaaa", port: "spec-v2" }, target: { node: "bbbbbbbb", port: "spec-v2" } },
      { source: { node: "aaaaaaaa", port: "spec-v2" }, target: { node: "cccccccc", port: "spec-v2" } },
      { source: { node: "aaaaaaaa", port: "verdict" }, target: { node: "cccccccc", port: "verdict" } },
    ]);
  });

  it("leaves an input alone when its edge carries another output of the same name's node", () => {
    const designer = makeNode({ id: "aaaaaaaa", outputs: [{ name: "spec" }, { name: "verdict" }] });
    const builder = makeNode({ id: "bbbbbbbb", inputs: [] });
    seedTabWithPipeline(
      makePipeline(
        [designer, builder],
        [{ source: { node: "aaaaaaaa", port: "verdict" }, target: { node: "bbbbbbbb", port: "spec" } }],
      ),
    );

    useEditStore.getState().updateNode("aaaaaaaa", { outputs: [{ name: "spec2" }, { name: "verdict" }] });

    const [edge] = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(edge.target).toEqual({ node: "bbbbbbbb", port: "spec" });
  });

  it("keeps a declared input's name: only an emergent input follows the rename", () => {
    const designer = makeNode({ id: "aaaaaaaa", outputs: [{ name: "result" }] });
    const end = makeNode({ id: "eeeeeeee", type: "end", inputs: [{ name: "result" }], outputs: [] });
    seedTabWithPipeline(
      makePipeline(
        [designer, end],
        [{ source: { node: "aaaaaaaa", port: "result" }, target: { node: "eeeeeeee", port: "result" } }],
      ),
    );

    useEditStore.getState().updateNode("aaaaaaaa", { outputs: [{ name: "report" }] });

    const [edge] = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(edge.source).toEqual({ node: "aaaaaaaa", port: "report" });
    expect(edge.target).toEqual({ node: "eeeeeeee", port: "result" });
  });

  // #843 / ADR-0073: an edge can carry SEVERAL outputs. A port rename must reach
  // every carried port, and losing one of two must not take the arrow with it.
  it("renames a carried port inside a multi-port edge", () => {
    const nodeA = makeNode({
      id: "aaaaaaaa",
      outputs: [
        { name: "out" },
        { name: "screenshots" },
      ],
    });
    const nodeB = makeNode({ id: "bbbbbbbb" });
    const edge: EdgeDef = {
      source: { node: "aaaaaaaa", ports: ["out", "screenshots"] },
      target: { node: "bbbbbbbb", port: "in" },
      when: { "screenshots.ready": { eq: true } },
    };
    seedTabWithPipeline(makePipeline([nodeA, nodeB], [edge]));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [
        { name: "out" },
        { name: "screens" },
      ],
    });

    const kept = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(kept).toHaveLength(1);
    expect(kept[0].source).toEqual({ node: "aaaaaaaa", ports: ["out", "screens"] });
    // The clause follows the rename rather than pointing at a port that is gone.
    expect(kept[0].when).toEqual({ "screens.ready": { eq: true } });
  });

  it("keeps a multi-port edge when only one of its carried ports is deleted", () => {
    const nodeA = makeNode({
      id: "aaaaaaaa",
      outputs: [
        { name: "out" },
        { name: "screenshots" },
      ],
    });
    const nodeB = makeNode({ id: "bbbbbbbb" });
    const edge: EdgeDef = {
      source: { node: "aaaaaaaa", ports: ["out", "screenshots"] },
      target: { node: "bbbbbbbb", port: "in" },
      when: { "screenshots.ready": { eq: true } },
    };
    seedTabWithPipeline(makePipeline([nodeA, nodeB], [edge]));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [{ name: "out" }],
    });

    const kept = useEditStore.getState().openTabs[0].pipeline.edges;
    expect(kept).toHaveLength(1);
    // Back to one carried port: the pre-#843 shape, and the clause loses the
    // qualifier along with the port it named.
    expect(kept[0].source).toEqual({ node: "aaaaaaaa", port: "out" });
    expect(kept[0].when).toEqual({ ready: { eq: true } });
  });

  it("renames edge target port when an input port is renamed", () => {
    const nodeA = makeNode({ id: "aaaaaaaa" });
    const nodeB = makeNode({
      id: "bbbbbbbb",
      inputs: [{ name: "data" }],
    });
    const edge: EdgeDef = {
      source: { node: "aaaaaaaa", port: "out" },
      target: { node: "bbbbbbbb", port: "data" },
    };
    seedTabWithPipeline(makePipeline([nodeA, nodeB], [edge]));

    useEditStore.getState().updateNode("bbbbbbbb", {
      inputs: [{ name: "payload" }],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    expect(tab.pipeline.edges[0].target.port).toBe("payload");
  });

  it("removes edge when a connected output port is deleted", () => {
    const nodeA = makeNode({
      id: "aaaaaaaa",
      outputs: [
        { name: "out" },
        { name: "screenshots" },
      ],
    });
    const nodeB = makeNode({ id: "bbbbbbbb" });
    const edges: EdgeDef[] = [
      { source: { node: "aaaaaaaa", port: "out" }, target: { node: "bbbbbbbb", port: "in" } },
      { source: { node: "aaaaaaaa", port: "screenshots" }, target: { node: "bbbbbbbb", port: "in" } },
    ];
    seedTabWithPipeline(makePipeline([nodeA, nodeB], edges));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [{ name: "out" }],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    expect(tab.pipeline.edges[0].source.port).toBe("out");
  });

  it("removes edge when a connected input port is deleted, on a node that declares its inputs", () => {
    const nodeA = makeNode({ id: "aaaaaaaa" });
    const nodeB = makeNode({
      id: "bbbbbbbb",
      type: "end",
      inputs: [
        { name: "in" },
        { name: "extra" },
      ],
    });
    const edges: EdgeDef[] = [
      { source: { node: "aaaaaaaa", port: "out" }, target: { node: "bbbbbbbb", port: "in" } },
      { source: { node: "aaaaaaaa", port: "out" }, target: { node: "bbbbbbbb", port: "extra" } },
    ];
    seedTabWithPipeline(makePipeline([nodeA, nodeB], edges));

    useEditStore.getState().updateNode("bbbbbbbb", {
      inputs: [{ name: "in" }],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(1);
    expect(tab.pipeline.edges[0].target.port).toBe("in");
  });

  // The inputs of an agent or script node are its edges: what it declares about
  // one of them says nothing of the others.
  it.each(["agent", "script"] as const)("keeps every edge into a node of type %s whose first input gets declared, or its last one no longer is", (type) => {
    const pick = makeNode({ id: "pick", outputs: [{ name: "spec" }] });
    const notes = makeNode({ id: "side", outputs: [{ name: "notes" }] });
    const build = makeNode({ id: "build", type, inputs: [] });
    const edges: EdgeDef[] = [
      { source: { node: "pick", port: "spec" }, target: { node: "build", port: "spec" } },
      { source: { node: "side", port: "notes" }, target: { node: "build", port: "notes" } },
    ];
    seedTabWithPipeline(makePipeline([pick, notes, build], edges));
    const shown = () => useEditStore.getState().openTabs[0].pipeline;

    useEditStore.getState().updateNode("build", { inputs: [{ name: "spec", required: true }] });
    expect(shown().edges).toEqual(edges);
    expect(shown().nodes[2].inputs).toEqual([{ name: "spec", required: true }]);

    useEditStore.getState().updateNode("build", { inputs: [] });
    expect(shown().edges).toEqual(edges);
  });

  it("carries what a node declares about an input along when the output that names it is renamed", () => {
    const pick = makeNode({ id: "pick", outputs: [{ name: "spec" }, { name: "plan" }] });
    const other = makeNode({ id: "other", outputs: [{ name: "spec" }] });
    const build = makeNode({ id: "build", inputs: [{ name: "spec", required: true }] });
    const pooled = makeNode({ id: "pooled", inputs: [{ name: "spec", required: true }] });
    const several = makeNode({ id: "several", inputs: [{ name: "spec", required: true }] });
    const edges: EdgeDef[] = [
      { source: { node: "pick", port: "spec" }, target: { node: "build", port: "spec" } },
      { source: { node: "pick", port: "spec" }, target: { node: "pooled", port: "spec" } },
      { source: { node: "other", port: "spec" }, target: { node: "pooled", port: "spec" } },
      { source: { node: "pick", ports: ["spec", "plan"] }, target: { node: "several", port: "in" } },
    ];
    seedTabWithPipeline(makePipeline([pick, other, build, pooled, several], edges));

    useEditStore.getState().updateNode("pick", { outputs: [{ name: "brief" }, { name: "plan" }] });

    const [, , renamed, still, carried] = useEditStore.getState().openTabs[0].pipeline.nodes;
    expect(renamed.inputs).toEqual([{ name: "brief", required: true }]);
    // Another node still brings `spec` there.
    expect(still.inputs).toEqual([{ name: "spec", required: true }]);
    expect(carried.inputs).toEqual([{ name: "brief", required: true }]);
  });

  it("does not affect edges on other nodes", () => {
    const nodeA = makeNode({
      id: "aaaaaaaa",
      outputs: [{ name: "out" }],
    });
    const nodeB = makeNode({
      id: "bbbbbbbb",
      outputs: [{ name: "out" }],
    });
    const nodeC = makeNode({ id: "cccccccc" });
    const edges: EdgeDef[] = [
      { source: { node: "aaaaaaaa", port: "out" }, target: { node: "cccccccc", port: "in" } },
      { source: { node: "bbbbbbbb", port: "out" }, target: { node: "cccccccc", port: "in" } },
    ];
    seedTabWithPipeline(makePipeline([nodeA, nodeB, nodeC], edges));

    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [{ name: "result" }],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(2);
    expect(tab.pipeline.edges[0].source.port).toBe("result");
    expect(tab.pipeline.edges[1].source.port).toBe("out");
  });

  // The "clears for-each over when deleting a port causes in-edge removal" test
  // was removed with the ForEach node type (#151) — its `over`-clearing side
  // effect no longer exists (a collection's `over` lives on the region). The
  // cascade-delete-edge-on-port-removal behaviour is covered by its own test
  // above.

  it("does not rename when old port name still exists in new array", () => {
    const node = makeNode({
      id: "aaaaaaaa",
      outputs: [
        { name: "alpha" },
        { name: "beta" },
      ],
    });
    const nodeB = makeNode({ id: "bbbbbbbb" });
    const edges: EdgeDef[] = [
      { source: { node: "aaaaaaaa", port: "alpha" }, target: { node: "bbbbbbbb", port: "in" } },
      { source: { node: "aaaaaaaa", port: "beta" }, target: { node: "bbbbbbbb", port: "in" } },
    ];
    seedTabWithPipeline(makePipeline([node, nodeB], edges));

    // Swap order: [beta, alpha] — same names, different indices
    useEditStore.getState().updateNode("aaaaaaaa", {
      outputs: [
        { name: "beta" },
        { name: "alpha" },
      ],
    });

    const tab = useEditStore.getState().openTabs[0];
    expect(tab.pipeline.edges).toHaveLength(2);
    expect(tab.pipeline.edges[0].source.port).toBe("alpha");
    expect(tab.pipeline.edges[1].source.port).toBe("beta");
  });
});

// #216 — open/delete/save must forward the list entry's scope to the API so a
// `library` (or `user`) pipeline never resolves to a same-named repo file.
describe("scope-qualified pipeline ops", () => {
  it("openPipeline forwards a library scope to fetchPipeline", async () => {
    mockFetchPipeline.mockResolvedValueOnce({
      id: "simple-bugfix",
      scope: "library",
      path: "/home/u/.pdo/library/pipelines/simple-bugfix.yaml",
      yaml: "name: simple-bugfix\n",
      pipeline: { name: "simple-bugfix", version: "1.0", variables: {}, nodes: [], edges: [] },
      prompts: {},
      diagnostics: [],
    });

    await useEditStore.getState().openPipeline("simple-bugfix", "library");

    expect(mockFetchPipeline).toHaveBeenCalledWith("simple-bugfix", "library");
    const tab = useEditStore.getState().openTabs.find((t) => t.id === "simple-bugfix");
    expect(tab?.scope).toBe("library");
  });

  it("removePipeline forwards a library scope to deletePipeline", async () => {
    await useEditStore.getState().removePipeline("simple-bugfix", "library");
    expect(mockDeletePipeline).toHaveBeenCalledWith("simple-bugfix", "library");
  });

  it("removePipeline without scope calls deletePipeline with undefined (repo/user default)", async () => {
    await useEditStore.getState().removePipeline("repo-pipe");
    expect(mockDeletePipeline).toHaveBeenCalledWith("repo-pipe", undefined);
  });

  it("removePipeline of a library entry leaves the same-id repo row in the list", async () => {
    const base = {
      id: "simple-bugfix",
      name: "simple-bugfix",
      path: "",
      node_count: 3,
      modified: null,
      variables: {},
      prompt_required: true, validation: { kind: "all" as const },
    };
    useEditStore.setState({
      pipelines: [
        { ...base, scope: legacyScope("repo") },
        { ...base, scope: legacyScope("library") },
      ],
    });

    await useEditStore.getState().removePipeline("simple-bugfix", "library");

    const remaining = useEditStore.getState().pipelines;
    expect(remaining).toHaveLength(1);
    expect(remaining[0].scope).toBe("repo");
  });

  it("save of a library-scoped tab forwards scope to savePipeline", async () => {
    useEditStore.setState({
      openTabs: [
        {
          id: "simple-bugfix",
          scope: "library",
          pipeline: { name: "simple-bugfix", version: "1.0", variables: {}, nodes: [], edges: [] },
          prompts: {},
          diagnostics: [],
          dirty: true,
          externalDirty: false,
        },
      ],
      activeTabId: "simple-bugfix",
    });

    await useEditStore.getState().save("simple-bugfix");

    expect(mockSavePipeline).toHaveBeenCalledWith(
      "simple-bugfix",
      expect.any(String),
      {},
      "library",
      undefined,
      undefined,
    );
  });
});

describe("undo/redo history (ADR-0014 / #226)", () => {
  function edge(s: string, t: string): EdgeDef {
    return { source: { node: s, port: "out" }, target: { node: t, port: "in" } };
  }
  const hist = (tabId = "test-tab") => useEditStore.getState().history[tabId];
  const activePipeline = () => useEditStore.getState().openTabs[0].pipeline;

  describe("push / pop round-trips", () => {
    it("addNode → undo removes it → redo re-adds it", () => {
      seedTabWithPipeline(makePipeline());
      useEditStore.getState().addNode(makeNode({ id: "n1", name: "worker" }));
      expect(activePipeline().nodes).toHaveLength(1);
      expect(hist().past).toHaveLength(1);
      expect(hist().future).toHaveLength(0);

      useEditStore.getState().undo();
      expect(activePipeline().nodes).toHaveLength(0);
      expect(hist().past).toHaveLength(0);
      expect(hist().future).toHaveLength(1);

      useEditStore.getState().redo();
      expect(activePipeline().nodes).toHaveLength(1);
      expect(activePipeline().nodes[0].id).toBe("n1");
      expect(hist().past).toHaveLength(1);
      expect(hist().future).toHaveLength(0);
    });

    it("deleteEdge → undo restores the edge → redo deletes again", () => {
      const a = makeNode({ id: "aaaa1111" });
      const b = makeNode({ id: "bbbb2222" });
      seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));

      useEditStore.getState().deleteEdge(0);
      expect(activePipeline().edges).toHaveLength(0);

      useEditStore.getState().undo();
      expect(activePipeline().edges).toHaveLength(1);
      expect(activePipeline().edges[0].source.node).toBe("aaaa1111");

      useEditStore.getState().redo();
      expect(activePipeline().edges).toHaveLength(0);
    });

    it("updateNodeViews → undo restores the original positions", () => {
      const a = makeNode({ id: "aaaa1111", view: { x: 10, y: 20 } });
      seedTabWithPipeline(makePipeline([a]));

      useEditStore.getState().updateNodeViews([{ id: "aaaa1111", x: 300, y: 400 }]);
      expect(activePipeline().nodes[0].view).toEqual({ x: 300, y: 400 });

      useEditStore.getState().undo();
      expect(activePipeline().nodes[0].view).toEqual({ x: 10, y: 20 });

      useEditStore.getState().redo();
      expect(activePipeline().nodes[0].view).toEqual({ x: 300, y: 400 });
    });

    it("duplicateNode → undo removes the copy", () => {
      const a = makeNode({ id: "aaaa1111", name: "src" });
      seedTabWithPipeline(makePipeline([a]));

      useEditStore.getState().duplicateNode("aaaa1111");
      expect(activePipeline().nodes).toHaveLength(2);

      useEditStore.getState().undo();
      expect(activePipeline().nodes).toHaveLength(1);
      expect(activePipeline().nodes[0].id).toBe("aaaa1111");
    });
  });

  describe("destroy-loop round-trip", () => {
    it("undo restores both the deleted last-cycle edge AND the loops: entry", () => {
      const a = makeNode({ id: "aaaa1111", name: "impl" });
      const b = makeNode({ id: "bbbb2222", name: "rev" });
      const pipeline = makePipeline(
        [a, b],
        [edge("aaaa1111", "bbbb2222"), edge("bbbb2222", "aaaa1111")],
      );
      pipeline.loops = [
        { id: "review_loop", kind: "bounded", members: ["aaaa1111", "bbbb2222"], max_iter: 3 },
      ];
      seedTabWithPipeline(pipeline);

      // Deleting the back-edge (index 1) destroys the bounded region.
      useEditStore.getState().deleteEdge(1);
      expect(activePipeline().edges).toHaveLength(1);
      expect(activePipeline().loops ?? []).toHaveLength(0);

      // The snapshot is the whole pipeline, so undo silently replays the
      // destroy in reverse — no DestroyLoopModal re-prompt — restoring both.
      useEditStore.getState().undo();
      expect(activePipeline().edges).toHaveLength(2);
      expect(activePipeline().loops).toHaveLength(1);
      expect(activePipeline().loops![0].id).toBe("review_loop");
      expect(activePipeline().loops![0].max_iter).toBe(3);
    });
  });

  describe("coalescing (time + key window)", () => {
    let nowSpy: ReturnType<typeof vi.spyOn>;
    beforeEach(() => {
      nowSpy = vi.spyOn(Date, "now");
    });
    afterEach(() => {
      nowSpy.mockRestore();
    });

    it("two same-key updates within the window collapse to ONE undo step", () => {
      seedTabWithPipeline(makePipeline());
      nowSpy.mockReturnValue(1000);
      useEditStore.getState().updatePipelineMeta({ name: "ab" });
      nowSpy.mockReturnValue(1200); // +200ms, < 500ms window
      useEditStore.getState().updatePipelineMeta({ name: "abc" });

      expect(hist().past).toHaveLength(1);
      useEditStore.getState().undo();
      // Reverts the WHOLE typed run, back to the pre-edit original name.
      expect(activePipeline().name).toBe("test");
      expect(hist().past).toHaveLength(0);
    });

    it("same-key updates beyond the window stay TWO undo steps", () => {
      seedTabWithPipeline(makePipeline());
      nowSpy.mockReturnValue(1000);
      useEditStore.getState().updatePipelineMeta({ name: "ab" });
      nowSpy.mockReturnValue(2000); // +1000ms, > 500ms window
      useEditStore.getState().updatePipelineMeta({ name: "abc" });

      expect(hist().past).toHaveLength(2);
      useEditStore.getState().undo();
      expect(activePipeline().name).toBe("ab");
      useEditStore.getState().undo();
      expect(activePipeline().name).toBe("test");
    });

    it("different keys within the window never coalesce", () => {
      seedTabWithPipeline(makePipeline());
      nowSpy.mockReturnValue(1000);
      useEditStore.getState().updatePipelineMeta({ name: "renamed" });
      nowSpy.mockReturnValue(1100); // within window, but a different field-set key
      useEditStore.getState().updatePipelineMeta({ version: "9.9" });

      expect(hist().past).toHaveLength(2);
    });

    it("a tracked edit never coalesces across an undo boundary", () => {
      seedTabWithPipeline(makePipeline());
      nowSpy.mockReturnValue(1000);
      useEditStore.getState().updatePipelineMeta({ name: "first" });
      useEditStore.getState().undo(); // resets lastKey/lastAt
      nowSpy.mockReturnValue(1100); // same key, within window, but post-undo
      useEditStore.getState().updatePipelineMeta({ name: "second" });
      // Must be a fresh entry, not coalesced onto the undone one.
      expect(hist().past).toHaveLength(1);
      expect(hist().future).toHaveLength(0); // the new edit cleared redo
    });
  });

  it("undo and redo restore output instructions edited through the inspector seam", () => {
    const original = makeNode({
      id: "writer01",
      outputs: [{
        name: "result",
        instructions: "Write the original summary.",
      }],
    });
    seedTabWithPipeline(makePipeline([original]));

    useEditStore.getState().updateNode("writer01", {
      outputs: [{
        ...original.outputs[0],
        instructions: "Write the revised summary.",
      }],
    });
    expect(activePipeline().nodes[0].outputs[0].instructions)
      .toBe("Write the revised summary.");

    useEditStore.getState().undo();
    expect(activePipeline().nodes[0].outputs[0].instructions)
      .toBe("Write the original summary.");

    useEditStore.getState().redo();
    expect(activePipeline().nodes[0].outputs[0].instructions)
      .toBe("Write the revised summary.");
  });

  describe("draw-edge fold (untracked target_side stamp)", () => {
    it("addEdge + untracked updateEdge = one undo step that removes the whole edge", () => {
      const a = makeNode({ id: "aaaa1111" });
      const b = makeNode({ id: "bbbb2222" });
      seedTabWithPipeline(makePipeline([a, b]));

      useEditStore.getState().addEdge(edge("aaaa1111", "bbbb2222"));
      // The arrival-side stamp the canvas fires for #168 — untracked.
      useEditStore.getState().updateEdge(0, { target_side: "top" }, { track: false });

      expect(activePipeline().edges).toHaveLength(1);
      expect(activePipeline().edges[0].target_side).toBe("top");
      expect(hist().past).toHaveLength(1); // only the addEdge push

      useEditStore.getState().undo();
      expect(activePipeline().edges).toHaveLength(0);
    });

    it("a tracked updateEdge (default) DOES push a history entry", () => {
      const a = makeNode({ id: "aaaa1111" });
      const b = makeNode({ id: "bbbb2222" });
      seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));

      useEditStore.getState().updateEdge(0, { target_side: "right" });
      expect(hist().past).toHaveLength(1);

      useEditStore.getState().undo();
      expect(activePipeline().edges[0].target_side).toBeUndefined();
    });
  });

  describe("history cap", () => {
    it("caps past at 50 entries, dropping the oldest first", () => {
      seedTabWithPipeline(makePipeline());
      for (let i = 0; i < 51; i++) {
        useEditStore.getState().addNode(makeNode({ id: `n${i}` }));
      }
      expect(activePipeline().nodes).toHaveLength(51);
      expect(hist().past).toHaveLength(50);
    });
  });

  describe("selection + no-op + isolation", () => {
    it("undo and redo reset the selection to none", () => {
      const a = makeNode({ id: "aaaa1111" });
      const b = makeNode({ id: "bbbb2222" });
      seedTabWithPipeline(makePipeline([a, b], [edge("aaaa1111", "bbbb2222")]));
      useEditStore.getState().addNode(makeNode({ id: "n1" }));
      useEditStore.getState().setSelection({ kind: "edge", id: null, edgeIndex: 0 });

      useEditStore.getState().undo();
      expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });

      useEditStore.getState().setSelection({ kind: "node", id: "aaaa1111" });
      useEditStore.getState().redo();
      expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
    });

    it("undo / redo are no-ops when their stack is empty", () => {
      seedTabWithPipeline(makePipeline([makeNode({ id: "aaaa1111" })]));
      const before = activePipeline();

      useEditStore.getState().undo();
      expect(activePipeline()).toBe(before); // unchanged reference

      useEditStore.getState().redo();
      expect(activePipeline()).toBe(before);
    });

    it("history is isolated per tab", () => {
      useEditStore.setState({
        openTabs: [
          { id: "A", scope: "repo", pipeline: makePipeline(), prompts: {}, diagnostics: [], dirty: false, externalDirty: false },
          { id: "B", scope: "repo", pipeline: makePipeline(), prompts: {}, diagnostics: [], dirty: false, externalDirty: false },
        ],
        activeTabId: "A",
        selection: { kind: "none", id: null },
        history: {},
      });

      useEditStore.getState().addNode(makeNode({ id: "a1" }));
      useEditStore.getState().setActiveTab("B");
      useEditStore.getState().addNode(makeNode({ id: "b1" }));

      expect(hist("A").past).toHaveLength(1);
      expect(hist("B").past).toHaveLength(1);

      // Undo on B must not touch A.
      useEditStore.getState().undo();
      const tabs = useEditStore.getState().openTabs;
      expect(tabs.find((t) => t.id === "A")!.pipeline.nodes).toHaveLength(1);
      expect(tabs.find((t) => t.id === "B")!.pipeline.nodes).toHaveLength(0);
    });
  });

  describe("copy-on-write guard (regression)", () => {
    it("undo restores the exact original pipeline reference (no in-place mutation leaked)", () => {
      seedTabWithPipeline(makePipeline([makeNode({ id: "aaaa1111" })]));
      const orig = activePipeline();
      const origNodes = orig.nodes;

      useEditStore.getState().addNode(makeNode({ id: "n2" }));
      // The mutation built a NEW pipeline object; the captured snapshot is frozen.
      expect(activePipeline()).not.toBe(orig);

      useEditStore.getState().undo();
      expect(activePipeline()).toBe(orig);
      expect(activePipeline().nodes).toBe(origNodes);
      expect(activePipeline().nodes).toHaveLength(1);
    });
  });

  describe("invalidation matrix", () => {
    function seedWithHistory(id = "test-tab", dirty = false) {
      seedTabWithPipeline(makePipeline());
      useEditStore.setState({ activeTabId: id, openTabs: useEditStore.getState().openTabs.map((t) => ({ ...t, id })) });
      // Push one real history entry, then force the desired dirty flag.
      useEditStore.getState().addNode(makeNode({ id: "seed" }));
      useEditStore.setState((s) => ({
        openTabs: s.openTabs.map((t) => (t.id === id ? { ...t, dirty } : t)),
      }));
      expect(useEditStore.getState().history[id].past.length).toBeGreaterThan(0);
    }

    it("CLEAR: a clean (non-dirty) external reload clears the stack", async () => {
      seedWithHistory("my-pipe", false);
      mockFetchPipeline.mockResolvedValueOnce({
        id: "my-pipe", scope: "repo", path: "/p.yaml", yaml: "",
        pipeline: EXTERNAL_PIPELINE, prompts: {}, diagnostics: [],
      });
      await useEditStore.getState().reloadPipeline("my-pipe");
      expect(useEditStore.getState().history["my-pipe"].past).toHaveLength(0);
      expect(useEditStore.getState().history["my-pipe"].future).toHaveLength(0);
    });

    it("KEEP: a dirty external reload keeps the tab and its stack", async () => {
      seedWithHistory("my-pipe", true);
      await useEditStore.getState().reloadPipeline("my-pipe");
      expect(useEditStore.getState().history["my-pipe"].past.length).toBeGreaterThan(0);
    });

    it("CLEAR: reloadFromLibrary clears the stack", async () => {
      seedWithHistory("my-pipe", true);
      mockSavePipeline.mockResolvedValueOnce({ ok: true });
      mockFetchPipeline.mockResolvedValueOnce({
        id: "my-pipe", scope: "repo", path: "/p.yaml", yaml: "",
        pipeline: EXTERNAL_PIPELINE, prompts: {}, diagnostics: [],
      });
      await useEditStore.getState().reloadFromLibrary("my-pipe", "name: lib\n");
      expect(useEditStore.getState().history["my-pipe"].past).toHaveLength(0);
    });

    it("KEEP: a successful save keeps the stack", async () => {
      seedWithHistory("my-pipe", true);
      mockSavePipeline.mockResolvedValueOnce({ ok: true });
      await useEditStore.getState().save("my-pipe");
      expect(useEditStore.getState().openTabs[0].dirty).toBe(false);
      expect(useEditStore.getState().history["my-pipe"].past.length).toBeGreaterThan(0);
    });

    it("DROP: closeTab removes the history slot", () => {
      seedWithHistory("my-pipe", true);
      useEditStore.getState().closeTab("my-pipe");
      expect(useEditStore.getState().history["my-pipe"]).toBeUndefined();
    });

    it("DROP: removePipeline removes the history slot", async () => {
      seedWithHistory("my-pipe", true);
      await useEditStore.getState().removePipeline("my-pipe");
      expect(useEditStore.getState().history["my-pipe"]).toBeUndefined();
    });

    it("DROP: a 404 self-close on a run tab removes the history slot", async () => {
      const tabId = "__run__archived";
      useEditStore.setState({
        openTabs: [
          {
            id: tabId, scope: "run",
            pipeline: makePipeline(), prompts: {}, diagnostics: [],
            // ADR-0085: an edit lands on a run tab only in « Edit for this run ».
            dirty: true, externalDirty: false, runId: "archived", runEditing: true,
          },
        ],
        activeTabId: tabId,
        selection: { kind: "none", id: null },
        history: {},
      });
      useEditStore.getState().addNode(makeNode({ id: "x" }));
      expect(useEditStore.getState().history[tabId].past.length).toBeGreaterThan(0);

      mockSaveRunPipeline.mockImplementationOnce(() =>
        Promise.reject(new ApiError("404", { status: 404 })),
      );
      await useEditStore.getState().save(tabId);
      expect(useEditStore.getState().history[tabId]).toBeUndefined();
    });
  });
});

// openPipeline is the action #320 wires to a Trigger click: it opens the
// trigger's pipeline in the canvas. These pin the three behaviors App relies on
// — fresh append + activate + selection reset, re-activate without duplicating,
// and scope forwarding (library-first, matching the daemon's fire-time resolve).
describe("openPipeline (#320 / #216 canvas-open)", () => {
  it("appends a tab, activates it, and resets selection to none on a fresh open", async () => {
    useEditStore.setState({
      openTabs: [],
      activeTabId: null,
      selection: { kind: "node", id: "some-node" },
    });

    await useEditStore.getState().openPipeline("pipe-a");

    const state = useEditStore.getState();
    expect(state.openTabs.map((t) => t.id)).toEqual(["pipe-a"]);
    expect(state.activeTabId).toBe("pipe-a");
    expect(state.selection).toEqual({ kind: "none", id: null });
  });

  it("re-activates an already-open tab without duplicating or re-fetching", async () => {
    await useEditStore.getState().openPipeline("pipe-a");
    // Simulate the user navigating away (another tab active, something selected).
    useEditStore.setState({
      activeTabId: null,
      selection: { kind: "node", id: "n1" },
    });

    await useEditStore.getState().openPipeline("pipe-a");

    const state = useEditStore.getState();
    expect(state.openTabs.filter((t) => t.id === "pipe-a")).toHaveLength(1);
    expect(state.activeTabId).toBe("pipe-a");
    expect(state.selection).toEqual({ kind: "none", id: null });
    // The already-open branch short-circuits before re-fetching.
    expect(mockFetchPipeline).toHaveBeenCalledTimes(1);
  });

  it("opens one tab when a double-click opens the pipeline twice before the fetch answers", async () => {
    await Promise.all([
      useEditStore.getState().openPipeline("pipe-a"),
      useEditStore.getState().openPipeline("pipe-a"),
    ]);

    const state = useEditStore.getState();
    expect(state.openTabs.filter((t) => t.id === "pipe-a")).toHaveLength(1);
    expect(state.activeTabId).toBe("pipe-a");
  });

  it("keeps the tab and its edits when the second open of a double-click answers after an edit", async () => {
    const detail = await fetchPipeline("pipe-b");
    let answerLate: (value: typeof detail) => void = () => {};
    vi.mocked(fetchPipeline)
      .mockResolvedValueOnce(detail)
      .mockReturnValueOnce(new Promise((resolve) => (answerLate = resolve)));

    const first = useEditStore.getState().openPipeline("pipe-b");
    const second = useEditStore.getState().openPipeline("pipe-b");
    await first;
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) => (t.id === "pipe-b" ? { ...t, dirty: true } : t)),
    }));
    answerLate(detail);
    await second;

    const tabs = useEditStore.getState().openTabs.filter((t) => t.id === "pipe-b");
    expect(tabs).toHaveLength(1);
    expect(tabs[0].dirty).toBe(true);
  });

  it("keeps the edited tab in single-tab mode when the second open of a double-click answers late", async () => {
    useEditStore.setState({ singleTabMode: true });
    const detail = await fetchPipeline("pipe-c");
    let answerLate: (value: typeof detail) => void = () => {};
    vi.mocked(fetchPipeline)
      .mockResolvedValueOnce(detail)
      .mockReturnValueOnce(new Promise((resolve) => (answerLate = resolve)));

    const first = useEditStore.getState().openPipeline("pipe-c");
    const second = useEditStore.getState().openPipeline("pipe-c");
    await first;
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) => (t.id === "pipe-c" ? { ...t, dirty: true } : t)),
    }));
    answerLate(detail);
    await second;

    const state = useEditStore.getState();
    expect(state.openTabs.map((t) => [t.id, t.dirty])).toEqual([["pipe-c", true]]);
    expect(state.pendingSingleTab).toBeNull();
  });

  it("forwards the scope arg to fetchPipeline for a library-scoped open", async () => {
    await useEditStore.getState().openPipeline("pipe-lib", "library");
    expect(mockFetchPipeline).toHaveBeenCalledWith("pipe-lib", "library");
  });

  it("passes scope undefined when omitted (repo/user resolution)", async () => {
    await useEditStore.getState().openPipeline("pipe-repo");
    expect(mockFetchPipeline).toHaveBeenCalledWith("pipe-repo", undefined);
  });
});

// #342 — mass-close primitive + single-tab mode.
describe("closeTabs (#342 atomic mass-close)", () => {
  function mkTab(id: string, over: Partial<OpenPipeline> = {}): OpenPipeline {
    return {
      id,
      scope: "repo",
      pipeline: { name: id, version: "1.0", variables: {}, nodes: [], edges: [] },
      prompts: {},
      diagnostics: [],
      dirty: false,
      externalDirty: false,
      ...over,
    };
  }
  function seedTabs(tabs: OpenPipeline[], activeTabId: string, selection: Selection = { kind: "none", id: null }) {
    useEditStore.setState({ openTabs: tabs, activeTabId, selection });
  }

  it("recomputes activeTabId to the rightmost survivor when the active tab closes", () => {
    seedTabs([mkTab("a"), mkTab("b"), mkTab("c")], "b");
    useEditStore.getState().closeTabs(["b"]);
    const s = useEditStore.getState();
    expect(s.openTabs.map((t) => t.id)).toEqual(["a", "c"]);
    expect(s.activeTabId).toBe("c");
    expect(s.selection).toEqual({ kind: "none", id: null });
  });

  it("leaves activeTabId unchanged when only background tabs close", () => {
    seedTabs([mkTab("a"), mkTab("b"), mkTab("c")], "b");
    useEditStore.getState().closeTabs(["a"]);
    const s = useEditStore.getState();
    expect(s.openTabs.map((t) => t.id)).toEqual(["b", "c"]);
    expect(s.activeTabId).toBe("b");
  });

  it("never points activeTabId at a tab that was just closed", () => {
    // Close both non-active tabs surrounding the active one.
    seedTabs([mkTab("a"), mkTab("b"), mkTab("c")], "b");
    useEditStore.getState().closeTabs(["a", "c"]);
    const s = useEditStore.getState();
    expect(s.activeTabId).toBe("b");
  });

  it("preserves the selection reference when a background tab closes (unlike closeTab)", () => {
    const sel = { kind: "node" as const, id: "n1" };
    seedTabs([mkTab("a"), mkTab("b")], "a", sel);
    useEditStore.getState().closeTabs(["b"]);
    // Same reference — no needless reconciliation churn.
    expect(useEditStore.getState().selection).toBe(sel);
  });

  it("resets selection when the active tab is among those closed", () => {
    const sel = { kind: "node" as const, id: "n1" };
    seedTabs([mkTab("a"), mkTab("b")], "a", sel);
    useEditStore.getState().closeTabs(["a"]);
    const s = useEditStore.getState();
    expect(s.activeTabId).toBe("b");
    expect(s.selection).toEqual({ kind: "none", id: null });
  });

  it("drops each closed tab's history slot by id, keeping survivors", () => {
    seedTabs([mkTab("a"), mkTab("b"), mkTab("c")], "a");
    const h = () => ({ past: [], future: [], lastKey: null, lastAt: 0 });
    useEditStore.setState({ history: { a: h(), b: h(), c: h() } });
    useEditStore.getState().closeTabs(["a", "c"]);
    const hist = useEditStore.getState().history;
    expect(hist.a).toBeUndefined();
    expect(hist.c).toBeUndefined();
    expect(hist.b).toBeDefined();
  });

  it("closing every tab empties openTabs and nulls activeTabId (Close all)", () => {
    seedTabs([mkTab("a"), mkTab("b")], "a");
    useEditStore.getState().closeTabs(["a", "b"]);
    const s = useEditStore.getState();
    expect(s.openTabs).toEqual([]);
    expect(s.activeTabId).toBeNull();
  });

  it("is a clean no-op on an empty id list (Close-to-the-right of the last tab)", () => {
    seedTabs([mkTab("a"), mkTab("b")], "b");
    useEditStore.getState().closeTabs([]);
    const s = useEditStore.getState();
    expect(s.openTabs.map((t) => t.id)).toEqual(["a", "b"]);
    expect(s.activeTabId).toBe("b");
  });
});

describe("single-tab mode (#342)", () => {
  function mkTab(id: string, over: Partial<OpenPipeline> = {}): OpenPipeline {
    return {
      id,
      scope: "repo",
      pipeline: { name: id, version: "1.0", variables: {}, nodes: [], edges: [] },
      prompts: {},
      diagnostics: [],
      dirty: false,
      externalDirty: false,
      ...over,
    };
  }

  describe("seam: openPipeline / openRunPipeline replace instead of append", () => {
    it("openPipeline replaces the current tab when singleTabMode is on and nothing is dirty", async () => {
      useEditStore.setState({ singleTabMode: true, openTabs: [mkTab("a")], activeTabId: "a" });
      await useEditStore.getState().openPipeline("pipe-b");
      const s = useEditStore.getState();
      expect(s.openTabs.map((t) => t.id)).toEqual(["pipe-b"]);
      expect(s.activeTabId).toBe("pipe-b");
      expect(s.pendingSingleTab).toBeNull();
    });

    it("openRunPipeline replaces the current tab when singleTabMode is on", async () => {
      useEditStore.setState({ singleTabMode: true, openTabs: [mkTab("a")], activeTabId: "a" });
      await useEditStore.getState().openRunPipeline("run-1");
      const s = useEditStore.getState();
      expect(s.openTabs.map((t) => t.id)).toEqual(["__run__run-1"]);
      expect(s.openTabs[0].runId).toBe("run-1");
    });

    it("drops the evicted tab's undo history on replace", async () => {
      const h = { past: [makePipeline([makeNode()])], future: [], lastKey: null, lastAt: 0 };
      useEditStore.setState({
        singleTabMode: true,
        openTabs: [mkTab("a")],
        activeTabId: "a",
        history: { a: h },
      });
      await useEditStore.getState().openPipeline("pipe-b");
      expect(useEditStore.getState().history["a"]).toBeUndefined();
    });

    it("still appends (never replaces) when singleTabMode is off", async () => {
      useEditStore.setState({ singleTabMode: false, openTabs: [mkTab("a")], activeTabId: "a" });
      await useEditStore.getState().openPipeline("pipe-b");
      expect(useEditStore.getState().openTabs.map((t) => t.id)).toEqual(["a", "pipe-b"]);
    });

    it("re-activates an already-open tab without replacing or re-fetching", async () => {
      useEditStore.setState({ singleTabMode: true, openTabs: [mkTab("a"), mkTab("pipe-b")], activeTabId: "a" });
      mockFetchPipeline.mockClear();
      await useEditStore.getState().openPipeline("pipe-b");
      const s = useEditStore.getState();
      // Already open → the early return activates it; no fetch, no eviction.
      expect(mockFetchPipeline).not.toHaveBeenCalled();
      expect(s.activeTabId).toBe("pipe-b");
      expect(s.openTabs.map((t) => t.id)).toEqual(["a", "pipe-b"]);
    });

    it("parks (does NOT replace) when the evicted tab is dirty, then confirm applies it", async () => {
      useEditStore.setState({
        singleTabMode: true,
        openTabs: [mkTab("a", { dirty: true })],
        activeTabId: "a",
      });
      await useEditStore.getState().openPipeline("pipe-b");
      // Parked — the dirty tab is untouched until the user decides.
      let s = useEditStore.getState();
      expect(s.pendingSingleTab).not.toBeNull();
      expect(s.pendingSingleTab!.tab!.id).toBe("pipe-b");
      expect(s.pendingSingleTab!.victims.map((t) => t.id)).toEqual(["a"]);
      expect(s.openTabs.map((t) => t.id)).toEqual(["a"]);

      useEditStore.getState().confirmPendingSingleTab();
      s = useEditStore.getState();
      expect(s.openTabs.map((t) => t.id)).toEqual(["pipe-b"]);
      expect(s.activeTabId).toBe("pipe-b");
      expect(s.pendingSingleTab).toBeNull();
    });

    it("cancel keeps the dirty tab and drops the parked open", async () => {
      useEditStore.setState({
        singleTabMode: true,
        openTabs: [mkTab("a", { dirty: true })],
        activeTabId: "a",
      });
      await useEditStore.getState().openPipeline("pipe-b");
      useEditStore.getState().cancelPendingSingleTab();
      const s = useEditStore.getState();
      expect(s.pendingSingleTab).toBeNull();
      expect(s.openTabs.map((t) => t.id)).toEqual(["a"]);
      expect(s.openTabs[0].dirty).toBe(true);
    });

    it("ignores externalDirty (a hot-reload flash is not unsaved work)", async () => {
      useEditStore.setState({
        singleTabMode: true,
        openTabs: [mkTab("a", { externalDirty: true })],
        activeTabId: "a",
      });
      await useEditStore.getState().openPipeline("pipe-b");
      // Replaced directly — no confirmation for a transient external flag.
      expect(useEditStore.getState().openTabs.map((t) => t.id)).toEqual(["pipe-b"]);
      expect(useEditStore.getState().pendingSingleTab).toBeNull();
    });
  });

  describe("setSingleTabMode", () => {
    it("persists to localStorage immediately at the change (Trap B)", () => {
      useEditStore.getState().setSingleTabMode(true);
      expect(localStorage.getItem("pdo.ui.tabsDisabled")).toBe("true");
      expect(useEditStore.getState().singleTabMode).toBe(true);
      useEditStore.getState().setSingleTabMode(false);
      expect(localStorage.getItem("pdo.ui.tabsDisabled")).toBe("false");
    });

    it("collapses to the active tab when enabling with several clean tabs", () => {
      useEditStore.setState({ openTabs: [mkTab("a"), mkTab("b"), mkTab("c")], activeTabId: "b" });
      useEditStore.getState().setSingleTabMode(true);
      const s = useEditStore.getState();
      expect(s.openTabs.map((t) => t.id)).toEqual(["b"]);
      expect(s.activeTabId).toBe("b");
      expect(s.pendingSingleTab).toBeNull();
    });

    it("parks the collapse when a non-active tab is dirty, keeping the active one on confirm", () => {
      useEditStore.setState({
        openTabs: [mkTab("a", { dirty: true }), mkTab("b"), mkTab("c")],
        activeTabId: "b",
      });
      useEditStore.getState().setSingleTabMode(true);
      let s = useEditStore.getState();
      // Nothing closed yet; the collapse is parked (tab === null).
      expect(s.pendingSingleTab).not.toBeNull();
      expect(s.pendingSingleTab!.tab).toBeNull();
      expect(s.openTabs).toHaveLength(3);
      // ...but the pref persisted immediately regardless of the confirmation.
      expect(s.singleTabMode).toBe(true);
      expect(localStorage.getItem("pdo.ui.tabsDisabled")).toBe("true");

      useEditStore.getState().confirmPendingSingleTab();
      s = useEditStore.getState();
      expect(s.openTabs.map((t) => t.id)).toEqual(["b"]);
      expect(s.activeTabId).toBe("b");
      expect(s.pendingSingleTab).toBeNull();
    });

    it("does nothing to tabs when disabling (accumulation resumes)", () => {
      useEditStore.setState({ singleTabMode: true, openTabs: [mkTab("a")], activeTabId: "a" });
      useEditStore.getState().setSingleTabMode(false);
      expect(useEditStore.getState().openTabs.map((t) => t.id)).toEqual(["a"]);
      expect(useEditStore.getState().singleTabMode).toBe(false);
    });

    it("is a no-op collapse when only one tab is open", () => {
      useEditStore.setState({ openTabs: [mkTab("a")], activeTabId: "a" });
      useEditStore.getState().setSingleTabMode(true);
      expect(useEditStore.getState().openTabs.map((t) => t.id)).toEqual(["a"]);
      expect(useEditStore.getState().pendingSingleTab).toBeNull();
    });
  });
});

// #774 — rename: the visible name and the file stem move together, so any
// id-keyed store slot must follow the daemon's final id.
describe("pipeline rename (#774)", () => {
  const before = {
    openTabs: [
      {
        id: "old-name",
        scope: "instance" as const,
        pipeline: { name: "old-name", version: "1.0", variables: {}, nodes: [], edges: [] },
        prompts: {},
        diagnostics: [],
        dirty: true,
        externalDirty: false,
      },
    ],
    activeTabId: "old-name" as const,
    lastSavedAt: { "old-name": 111 },
    history: {
      "old-name": {
        past: [{ name: "old-name", version: "1.0", variables: {}, nodes: [], edges: [] }],
        future: [],
        lastKey: null,
        lastAt: 0,
      },
    },
  };

  it("save rekeys the open tab when the daemon renamed the file", async () => {
    useEditStore.setState({ ...before });
    mockSavePipeline.mockResolvedValueOnce({ ok: true, id: "fresh-stem", renamed: true });

    await useEditStore.getState().save("old-name");

    const s = useEditStore.getState();
    expect(s.openTabs).toHaveLength(1);
    expect(s.openTabs[0].id).toBe("fresh-stem");
    expect(s.openTabs[0].dirty).toBe(false);
    expect(s.activeTabId).toBe("fresh-stem");
    // Every id-keyed slot moved with the tab; no stale "old-name" residue.
    expect(s.lastSavedAt["fresh-stem"]).toBeGreaterThan(0);
    expect(s.lastSavedAt["old-name"]).toBeUndefined();
    expect(s.history["fresh-stem"]).toBeDefined();
    expect(s.history["old-name"]).toBeUndefined();
    // #948: the rekey is recorded so the right-pane router keeps Pipeline info open.
    expect(s.lastRekey).toEqual({ from: "old-name", to: "fresh-stem" });
  });

  it("save keeps the tab in place when the stem is unchanged", async () => {
    useEditStore.setState({ ...before, activeTabId: "old-name" });
    mockSavePipeline.mockResolvedValueOnce({ ok: true, id: "old-name", renamed: false });

    await useEditStore.getState().save("old-name");

    const s = useEditStore.getState();
    expect(s.openTabs[0].id).toBe("old-name");
    expect(s.openTabs[0].dirty).toBe(false);
    expect(s.activeTabId).toBe("old-name");
  });

  it("renamePipeline refreshes the list and rekeys the open tab", async () => {
    useEditStore.setState({ ...before });
    mockRenamePipeline.mockResolvedValueOnce({
      ok: true,
      id: "renamed-pipeline",
      name: "Renamed Pipeline",
    });
    mockFetchPipelines.mockResolvedValueOnce([
      { prompt_required: true, validation: { kind: "all" },
        id: "renamed-pipeline",
        name: "Renamed Pipeline",
        scope: "instance",
        path: "",
        node_count: 0,
        modified: null,
        variables: {},
      },
    ]);

    await useEditStore.getState().renamePipeline("old-name", "Renamed Pipeline");

    expect(mockRenamePipeline).toHaveBeenCalledWith("old-name", "Renamed Pipeline");
    const s = useEditStore.getState();
    expect(s.pipelines).toHaveLength(1);
    expect(s.pipelines[0].id).toBe("renamed-pipeline");
    expect(s.openTabs[0].id).toBe("renamed-pipeline");
    expect(s.openTabs[0].pipeline.name).toBe("Renamed Pipeline");
    expect(s.activeTabId).toBe("renamed-pipeline");
    // Undo history survives: a rename is an identity change, not a content change.
    expect(s.history["renamed-pipeline"]).toBeDefined();
    expect(s.history["old-name"]).toBeUndefined();
  });

  it("renamePipeline leaves the tab untouched when the stem is unchanged", async () => {
    useEditStore.setState({ ...before });
    mockRenamePipeline.mockResolvedValueOnce({ ok: true, id: "old-name", renamed: false });
    mockFetchPipelines.mockResolvedValueOnce([]);

    await useEditStore.getState().renamePipeline("old-name", "old-name");

    expect(useEditStore.getState().openTabs[0].id).toBe("old-name");
  });
});

describe("ADR-0085 run tab: « pilotage » locked, « Edit for this run » unlocks", () => {
  const tabId = "__run__r1";
  function seedRunTab(extra: Partial<OpenPipeline> = {}) {
    useEditStore.setState({
      openTabs: [
        {
          id: tabId,
          scope: "run",
          pipeline: makePipeline([makeNode({ id: "worker" })]),
          prompts: { worker: "old prompt" },
          diagnostics: [],
          dirty: false,
          externalDirty: false,
          runId: "r1",
          ...extra,
        },
      ],
      activeTabId: tabId,
      selection: { kind: "none", id: null },
      lastSavedAt: {},
      history: {},
    });
  }
  const tab = () => useEditStore.getState().openTabs.find((t) => t.id === tabId)!;

  beforeEach(() => {
    mockSaveRunPipeline.mockClear();
    vi.mocked(overwriteDefaultPipelineFromRun).mockClear();
  });

  it("refuses every definition change while the run is followed", () => {
    seedRunTab();
    const store = useEditStore.getState();
    store.addNode(makeNode({ id: "extra" }));
    store.updateNode("worker", { name: "Renamed" });
    store.updatePrompt("worker", "new prompt");
    store.updateNodeViews([{ id: "worker", x: 999, y: 999 }]);
    store.deleteNode("worker");
    store.updatePipelineMeta({ name: "renamed" });
    store.undo();
    expect(tab().dirty).toBe(false);
    expect(tab().pipeline.nodes.map((n) => n.id)).toEqual(["worker"]);
    expect(tab().pipeline.nodes[0].name).toBe("Default");
    expect(tab().pipeline.nodes[0].view).toEqual({ x: 100, y: 100 });
    expect(tab().pipeline.name).toBe("test");
    expect(tab().prompts.worker).toBe("old prompt");
  });

  it("a pipeline tab stays editable directly", () => {
    seedTabWithPipeline(makePipeline([makeNode({ id: "worker" })]));
    useEditStore.getState().updateNode("worker", { name: "Renamed" });
    const t = useEditStore.getState().openTabs[0];
    expect(t.dirty).toBe(true);
    expect(t.pipeline.nodes[0].name).toBe("Renamed");
  });

  it("« Edit for this run » unlocks the tab; a save writes the run snapshot only", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updatePrompt("worker", "new prompt");
    expect(tab().dirty).toBe(true);
    await useEditStore.getState().save(tabId);
    expect(mockSaveRunPipeline).toHaveBeenCalledWith("r1", expect.any(String), { worker: "new prompt" });
    expect(overwriteDefaultPipelineFromRun).not.toHaveBeenCalled();
    expect(tab().dirty).toBe(false);
  });

  it("« Edit for this run » never unlocks a pipeline tab into a run tab", () => {
    seedTabWithPipeline(makePipeline([makeNode({ id: "worker" })]));
    useEditStore.getState().startRunEditing("test-tab");
    expect(useEditStore.getState().openTabs[0].runEditing).toBeUndefined();
  });

  it("« Finish editing » with nothing unsaved locks again and keeps the content", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    await useEditStore.getState().finishRunEditing(tabId);
    expect(tab().runEditing).toBe(false);
    expect(tab().prompts.worker).toBe("old prompt");
    useEditStore.getState().updatePrompt("worker", "again");
    expect(tab().prompts.worker).toBe("old prompt");
  });

  it("« Finish editing » discards unsaved edits back to the run snapshot", async () => {
    seedRunTab();
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce({
      scope: "run",
      pipeline: makePipeline([makeNode({ id: "worker" })]),
      prompts: { worker: "old prompt" },
      diagnostics: [],
    } as unknown as Awaited<ReturnType<typeof fetchRunPipeline>>);
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updatePrompt("worker", "draft");
    await useEditStore.getState().finishRunEditing(tabId);
    expect(tab().runEditing).toBe(false);
    expect(tab().dirty).toBe(false);
    expect(tab().prompts.worker).toBe("old prompt");
    expect(mockSaveRunPipeline).not.toHaveBeenCalled();
  });

  it("« Overwrite default pipeline » saves for the run first, then overwrites", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updatePrompt("worker", "new prompt");
    await useEditStore.getState().overwriteDefaultPipeline(tabId);
    expect(mockSaveRunPipeline).toHaveBeenCalledTimes(1);
    expect(overwriteDefaultPipelineFromRun).toHaveBeenCalledWith("r1");
    const saveOrder = mockSaveRunPipeline.mock.invocationCallOrder[0];
    const overwriteOrder = vi.mocked(overwriteDefaultPipelineFromRun).mock.invocationCallOrder[0];
    expect(saveOrder).toBeLessThan(overwriteOrder);
  });

  it("does not overwrite when the save for the run fails", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updatePrompt("worker", "new prompt");
    mockSaveRunPipeline.mockRejectedValueOnce(new ApiError("mutation rejected", { status: 409 }));
    await expect(useEditStore.getState().overwriteDefaultPipeline(tabId)).rejects.toThrow("mutation rejected");
    expect(overwriteDefaultPipelineFromRun).not.toHaveBeenCalled();
  });
});

describe("a tab switch keeps each tab's selection", () => {
  function twoTabs() {
    const tab = (id: string, runId?: string) => ({
      id,
      scope: "repo" as const,
      pipeline: makePipeline([makeNode({ id: "check" }), makeNode({ id: "work" })]),
      prompts: {},
      diagnostics: [],
      dirty: false,
      externalDirty: false,
      ...(runId ? { runId } : {}),
    });
    useEditStore.setState({
      openTabs: [tab("__run__r1", "r1"), tab("flow")],
      activeTabId: "__run__r1",
      selection: { kind: "none", id: null },
    });
  }

  it("shows the node selected on a tab again when the tab comes back", () => {
    twoTabs();
    useEditStore.getState().setSelection({ kind: "node", id: "check" });
    useEditStore.getState().setActiveTab("flow");
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
    useEditStore.getState().setSelection({ kind: "node", id: "work" });
    useEditStore.getState().setActiveTab("__run__r1");
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "check" });
    useEditStore.getState().setActiveTab("flow");
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "work" });
  });

  it("brings back nothing when the selected node is gone", () => {
    twoTabs();
    useEditStore.getState().setSelection({ kind: "node", id: "check" });
    useEditStore.getState().setActiveTab("flow");
    useEditStore.setState((s) => ({
      openTabs: s.openTabs.map((t) =>
        t.id === "__run__r1" ? { ...t, pipeline: { ...t.pipeline, nodes: t.pipeline.nodes.filter((n) => n.id !== "check") } } : t,
      ),
    }));
    useEditStore.getState().setActiveTab("__run__r1");
    expect(useEditStore.getState().selection).toEqual({ kind: "none", id: null });
  });

  it("keeps the selection when the active tab is asked for again", () => {
    twoTabs();
    useEditStore.getState().setSelection({ kind: "node", id: "work" });
    useEditStore.getState().setActiveTab("__run__r1");
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "work" });
  });
});

describe("closing a tab hands the front to another with its own selection", () => {
  function threeTabs() {
    const tab = (id: string) => ({
      id,
      scope: "repo" as const,
      pipeline: makePipeline([makeNode({ id: "check" }), makeNode({ id: "work" })]),
      prompts: {},
      diagnostics: [],
      dirty: false,
      externalDirty: false,
    });
    useEditStore.setState({
      openTabs: [tab("A"), tab("B"), tab("C")],
      activeTabId: "A",
      selection: { kind: "none", id: null },
    });
  }

  it("brings back the selection of the tab that takes the front", () => {
    threeTabs();
    useEditStore.getState().setActiveTab("C");
    useEditStore.getState().setSelection({ kind: "node", id: "work" });
    useEditStore.getState().setActiveTab("A");
    useEditStore.getState().closeTab("A");
    expect(useEditStore.getState().activeTabId).toBe("C");
    expect(useEditStore.getState().selection).toEqual({ kind: "node", id: "work" });
  });

  it("forgets the selection of a closed tab", () => {
    threeTabs();
    useEditStore.getState().setActiveTab("C");
    useEditStore.getState().setSelection({ kind: "node", id: "work" });
    useEditStore.getState().setActiveTab("A");
    useEditStore.getState().closeTabs(["C"]);
    expect(useEditStore.getState().tabSelections.C).toBeUndefined();
  });

  it("brings back nothing for a region since deleted", () => {
    threeTabs();
    useEditStore.getState().setActiveTab("C");
    useEditStore.getState().setSelection({ kind: "region", id: null, regionId: "loop" });
    useEditStore.getState().setActiveTab("A");
    useEditStore.getState().setActiveTab("C");
    expect(useEditStore.getState().selection.kind).toBe("none");
  });
});

describe("CORE-218: the cost cap of a loop, edited for this run", () => {
  const tabId = "__run__r1";
  const capped = (max_cost_usd: number | string | null): EditorPipelineDef => ({
    ...makePipeline([makeNode({ id: "impl" }), makeNode({ id: "rev" })]),
    loops: [{ id: "review_loop", kind: "bounded" as const, members: ["impl", "rev"], max_iter: 5, max_cost_usd }],
  });
  function seedRunTab(pipeline = capped(5)) {
    useEditStore.setState({
      openTabs: [
        {
          id: tabId,
          scope: "run",
          pipeline,
          prompts: {},
          diagnostics: [],
          dirty: false,
          externalDirty: false,
          runId: "r1",
        },
      ],
      activeTabId: tabId,
      selection: { kind: "none", id: null },
      lastSavedAt: {},
      history: {},
    });
  }
  const tab = () => useEditStore.getState().openTabs.find((t) => t.id === tabId)!;
  const snapshot = (max_cost_usd: number | null) =>
    ({ scope: "run", pipeline: capped(max_cost_usd), prompts: {}, diagnostics: [] }) as unknown as Awaited<
      ReturnType<typeof fetchRunPipeline>
    >;
  const run = (overrides?: Record<string, number | null>, extra: Partial<RunState> = {}) =>
    ({ run_id: "r1", region_max_cost_overrides: overrides, ...extra }) as unknown as RunState;

  beforeEach(() => {
    vi.mocked(setRegionMaxCost).mockClear();
    vi.mocked(fetchRun).mockClear();
    vi.mocked(fetchRunPipeline).mockClear();
  });

  it("« Edit for this run » starts from the caps the Run applies, without a change to save", () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 4 }));
    expect(tab().runEditing).toBe(true);
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(4);
    expect(tab().dirty).toBe(false);
    // Already editing: a second start never overwrites what was typed.
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 9 });
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 4 }));
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(9);
  });

  it("Save issues set_region_max_cost for a cap it changed, which resumes the Run", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 8 });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run());

    await useEditStore.getState().save(tabId);

    expect(mockSaveRunPipeline).toHaveBeenCalledWith("r1", expect.stringContaining("max_cost_usd: 8"), {});
    expect(setRegionMaxCost).toHaveBeenCalledWith("r1", "review_loop", 8);
    expect(vi.mocked(setRegionMaxCost).mock.invocationCallOrder[0]).toBeGreaterThan(
      mockSaveRunPipeline.mock.invocationCallOrder.at(-1)!,
    );
    expect(tab().dirty).toBe(false);
    expect(tab().saveError).toBeUndefined();
  });

  it("✕ removes the cap with null", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: null });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run());

    await useEditStore.getState().save(tabId);

    expect(setRegionMaxCost).toHaveBeenCalledWith("r1", "review_loop", null);
  });

  it("compares with the Run's override, not the YAML: an untouched cap issues nothing", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 4 }));
    useEditStore.getState().updateNode("impl", { name: "Renamed" });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run({ review_loop: 4 }));

    await useEditStore.getState().save(tabId);

    expect(mockSaveRunPipeline).toHaveBeenCalled();
    expect(setRegionMaxCost).not.toHaveBeenCalled();
  });

  it("a cap the Run refuses keeps the save and says so on the tab", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 8 });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run());
    vi.mocked(setRegionMaxCost).mockRejectedValueOnce(new Error("operation refused"));

    await useEditStore.getState().save(tabId);

    expect(tab().dirty).toBe(false);
    expect(tab().saveError?.message).toBe(
      "Saved, but the cost cap of 'review_loop' was not applied to the run: operation refused",
    );
  });

  it("says so when what the Run applies could not be read: the YAML is saved, no cap command sent", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 8 });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockRejectedValueOnce(new Error("offline"));

    await useEditStore.getState().save(tabId);

    expect(mockSaveRunPipeline).toHaveBeenCalled();
    expect(setRegionMaxCost).not.toHaveBeenCalled();
    expect(tab().saveError?.message).toBe(
      "Saved, but the run's cost caps could not be read, so a changed cap was not applied to it: offline",
    );
  });

  it("keeps a `$var` cap's expression in the YAML, and a Save that leaves it issues nothing", async () => {
    seedRunTab(capped("$budget"));
    useEditStore.getState().startRunEditing(tabId, run(undefined, { variables: { budget: 5 } }));
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe("$budget");
    expect(tab().runCostCaps).toEqual({ review_loop: { usd: 5, yaml: "$budget" } });
    expect(tab().dirty).toBe(false);
    useEditStore.getState().updateNode("impl", { name: "Renamed" });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(
      ({ scope: "run", pipeline: capped("$budget"), prompts: {}, diagnostics: [] }) as unknown as Awaited<
        ReturnType<typeof fetchRunPipeline>
      >,
    );
    vi.mocked(fetchRun).mockResolvedValueOnce(run(undefined, { variables: { budget: 5 } }));

    await useEditStore.getState().save(tabId);

    expect(mockSaveRunPipeline).toHaveBeenCalledWith("r1", expect.stringContaining("max_cost_usd: $budget"), {});
    expect(setRegionMaxCost).not.toHaveBeenCalled();
  });

  it("a Save while a cap changed outside has not reached the tab yet does not put the old one back", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 8 }));
    useEditStore.getState().updateNode("impl", { name: "Renamed" });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run({ review_loop: 4 }));

    await useEditStore.getState().save(tabId);

    expect(setRegionMaxCost).not.toHaveBeenCalled();
  });

  it("takes the saved cap as the Run's: a later outside change still reaches the tab", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 5 }));
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 8 });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run({ review_loop: 5 }));
    await useEditStore.getState().save(tabId);
    expect(setRegionMaxCost).toHaveBeenCalledWith("r1", "review_loop", 8);
    expect(tab().runCostCaps).toEqual({ review_loop: { usd: 8, yaml: 8 } });

    // The CLI lowers it before the tab saw the 8 arrive.
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(4);
  });

  it("a cap followed while a Save runs stays followed once it ends", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 8 }));
    useEditStore.getState().updateNode("impl", { name: "Renamed" });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    let answer!: (r: RunState) => void;
    vi.mocked(fetchRun).mockReturnValueOnce(new Promise<RunState>((resolve) => (answer = resolve)));

    const saving = useEditStore.getState().save(tabId);
    // The CLI lowers the cap to 4 while the save reads the Run.
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    answer(run({ review_loop: 8 }));
    await saving;

    expect(setRegionMaxCost).not.toHaveBeenCalled();
    expect(tab().runCostCaps).toEqual({ review_loop: { usd: 4, yaml: 4 } });
    // Still followed: the next outside change reaches the tab.
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 3 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(3);
  });

  it("a refused cap is tried again on the next Save, and follows the Run again once undone", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 8 }));
    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 12 });
    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run({ review_loop: 8 }));
    vi.mocked(setRegionMaxCost).mockRejectedValueOnce(new Error("offline"));
    await useEditStore.getState().save(tabId);
    expect(tab().runCostCaps).toEqual({ review_loop: { usd: 8, yaml: 8 } });

    useEditStore.getState().undo();
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(8);
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(4);
  });

  it("follows a cap changed outside the tab while untouched, so a Save does not put the old one back", async () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 8 }));
    useEditStore.getState().updateNode("impl", { name: "Renamed" });
    // `pdo run region … --max-cost 4` while the tab is open.
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(4);
    expect(tab().pipeline.nodes[0].name).toBe("Renamed");
    // An undo does not bring the stale cap back either.
    useEditStore.getState().undo();
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(4);
    useEditStore.getState().redo();

    vi.mocked(fetchRunPipeline).mockResolvedValueOnce(snapshot(5));
    vi.mocked(fetchRun).mockResolvedValueOnce(run({ review_loop: 4 }));
    await useEditStore.getState().save(tabId);

    expect(setRegionMaxCost).not.toHaveBeenCalled();
  });

  it("keeps a cap the user typed when the Run's moves meanwhile, and nothing moves for the same overrides", () => {
    seedRunTab();
    useEditStore.getState().startRunEditing(tabId, run({ review_loop: 8 }));
    const before = tab();
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 8 });
    expect(tab()).toBe(before);

    useEditStore.getState().updateRegion("review_loop", { max_cost_usd: 12 });
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(12);
    expect(tab().runCostCaps).toEqual({ review_loop: { usd: 4, yaml: 8 } });
  });

  it("follows nothing on a tab that is not edited for its run", () => {
    seedRunTab();
    useEditStore.getState().followRunCostCaps(tabId, { review_loop: 4 });
    expect(tab().pipeline.loops?.[0].max_cost_usd).toBe(5);
  });

  it("reads nothing more for a run tab with no bounded loop", async () => {
    seedRunTab(makePipeline([makeNode({ id: "worker" })]));
    useEditStore.getState().startRunEditing(tabId);
    useEditStore.getState().updateNode("worker", { name: "Renamed" });

    await useEditStore.getState().save(tabId);

    expect(fetchRun).not.toHaveBeenCalled();
    expect(setRegionMaxCost).not.toHaveBeenCalled();
  });
});
