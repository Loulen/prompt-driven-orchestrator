import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { LibraryPipelineEntry } from "../pipeline/api/libraryPipelines";
import type { LibraryEntry } from "../pipeline/model/library";
import type { EditorNodeDef, EditorPipelineDef } from "../pipeline/model/pipeline";
import { fakeDaemon, later, refused as refusedWith, settle, Status } from "../test/daemon";
import { table } from "../test/table";
import { computeSyncState, useLibrary, useLibraryState } from "./useLibrary";
import { pipelinesEquivalent, shouldPromptLibraryUpdate, useLibraryPipelines, usePipelineLibraryState } from "./useLibraryPipelines";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const VERDICT = { verdict: { type: "enum", allowed: ["PASS", "FAIL"] } } as const;
const port = (name: string, more: object = {}) => ({ name, repeated: false, ...more });
const ON_CANVAS: EditorNodeDef = {
  id: "n1", name: "reviewer", type: "agent", interactive: false, inputs: [port("in")], outputs: [port("review", { frontmatter: VERDICT, when: { iter: { gte: 1 } }, instructions: "Say why." })],
};
const KEPT = { name: "reviewer", type: "agent", interactive: false, prompt: "Review it.", inputs: ON_CANVAS.inputs, outputs: ON_CANVAS.outputs } as LibraryEntry;
const live = (more: object = {}) => [{ name: "progress", ...more }];

it("a node knows whether its copy in the library still says the same, field by field", () => {
  const compared = (canvas: Partial<EditorNodeDef>, kept: Partial<LibraryEntry> = {}, prompt = "Review it.") =>
    computeSyncState({ ...ON_CANVAS, ...canvas }, prompt, [{ ...KEPT, name: "other", prompt: "x" }, { ...KEPT, ...kept }]);
  const both = (field: Partial<EditorNodeDef> & Partial<LibraryEntry>) => compared(field, field);
  const output = (more: object) => ({ outputs: [{ ...ON_CANVAS.outputs[0], ...more }] });
  const same: Record<string, string> = {
    "as it was kept": compared({}),
    "nothing chosen, written or not": compared({ model: null, effort: null, on_demand: false, free_live_artifacts: false, live_artifacts: [], isolated_worktree: null as never }, { model: undefined }),
    "the workspace its type has by default": compared({ isolated_worktree: false }, { isolated_worktree: null }),
    "the same choices": both({ model: "opus", effort: "high", isolated_worktree: true, on_demand: true, free_live_artifacts: true, live_artifacts: live() }),
    "a live artifact, its defaults written or not": compared({ live_artifacts: live({ port_type: "markdown", instructions: "  ", frontmatter: null }) }, { live_artifacts: live() }),
    "a schema with its keys in another order": compared(output({ frontmatter: { verdict: { allowed: ["PASS", "FAIL"], type: "enum" } } })),
    "a place on the canvas": compared({ view: { x: 4, y: 5 } }),
  };
  expect(same).toEqual(Object.fromEntries(Object.keys(same).map((name) => [name, "synced"])));
  const other: Record<string, string> = {
    prompt: compared({}, {}, "Review it twice."),
    type: compared({ type: "script" }),
    interactive: compared({ interactive: true }),
    model: compared({ model: "opus" }, { model: "haiku" }),
    "a model gained": compared({ model: "opus" }),
    effort: compared({ effort: "low" }, { effort: "high" }),
    "an effort lost": compared({}, { effort: "high" }),
    workspace: compared({ isolated_worktree: true }),
    "on demand": compared({ on_demand: true }),
    "free live artifacts": compared({}, { free_live_artifacts: true }),
    "a live artifact": compared({ live_artifacts: live() }),
    "its instructions": compared({ live_artifacts: live({ instructions: "Every step" }) }, { live_artifacts: live() }),
    "its type": compared({ live_artifacts: live({ port_type: "html" }) }, { live_artifacts: live() }),
    "its schema": compared({ live_artifacts: live() }, { live_artifacts: live({ frontmatter: VERDICT }) }),
    "its name": compared({ live_artifacts: live({ name: "log" }) }, { live_artifacts: live() }),
    "an input more": compared({ inputs: [port("in"), port("spec")] }),
    "an input's name": compared({ inputs: [port("task")] }),
    "an output less": compared({ outputs: [] }),
    "an output's schema": compared(output({ frontmatter: undefined })),
    "an output's condition": compared(output({ when: undefined })),
    "an output's instructions": compared(output({ instructions: undefined })),
  };
  expect(other).toEqual(Object.fromEntries(Object.keys(other).map((name) => [name, "diverged"])));
  expect([compared({ name: "unknown" }), compared({ name: null as never }), computeSyncState(ON_CANVAS, "", [])]).toEqual(["outline", "outline", "outline"]);
  const { result, rerender } = renderHook(({ node, prompt }) => useLibraryState(node, prompt, [KEPT]), { initialProps: { node: ON_CANVAS as EditorNodeDef | null, prompt: "Review it." } });
  const seen = [result.current];
  for (const props of [{ node: ON_CANVAS, prompt: "" }, { node: null, prompt: "" }]) {
    rerender(props);
    seen.push(result.current);
  }
  expect(seen).toEqual(["synced", "diverged", "outline"]);
});

const node = (id: string, more: Partial<EditorNodeDef> = {}): EditorNodeDef => ({ id, name: id, type: "agent", interactive: false, inputs: [{ name: "in" }], outputs: [{ name: "out" }], ...more });
const wire = (more: object = {}) => ({ source: { node: "a", port: "out" }, target: { node: "b", port: "in" }, ...more });
const pipeline = (more: Partial<EditorPipelineDef> = {}): EditorPipelineDef => ({ name: "P", variables: { x: { type: "string", default: "1" }, y: { type: "string", default: "2" } }, nodes: [node("a"), node("b")], edges: [wire()], ...more });
const kept = (more: Partial<LibraryPipelineEntry> = {}): LibraryPipelineEntry => ({ id: "p", name: "P", scope: "repo", node_count: 2, modified: null, yaml: "v2", pipeline: pipeline(), prompts: { a: "Plan.", b: "" }, ...more });

it("two pipelines are the same whatever their layout and the order they were written in, and nothing else", () => {
  const edge = (more: object) => pipeline({ edges: [wire(more)] });
  const first = (more: Partial<EditorNodeDef>) => pipeline({ nodes: [node("a", more), node("b")] });
  const note = (id: string, x: number, content = "Read me") => pipeline({ notes: [{ id, content, view: { x, y: 0 } }] });
  const same: Record<string, [EditorPipelineDef, EditorPipelineDef]> = {
    "a card moved": [first({ view: { x: 0, y: 0 } }), first({ view: { x: 999, y: -42 } })],
    "a card without a place": [first({ view: { x: 0, y: 0 } }), first({})],
    "an edge drawn by hand": [edge({ mode: "manual", waypoints: [{ x: 1, y: 2 }], target_side: "top", source_anchor: { side: "bottom", offset: 4 }, target_anchor: { side: "top", offset: 4 } }), edge({})],
    "the names on an edge, where they are, and what is over what": [edge({ show_output_labels: true, output_label_pos: { out: { x: 1, y: 2 } }, condition_label_pos: { x: 1, y: 2 }, below_nodes: true }), edge({})],
    "a note": [note("n", 1), pipeline()],
    "a note edited and moved": [note("n", 1), note("n", 9, "Read me again")],
    "the grid": [pipeline({ grid_size: "S" }), pipeline()],
    "the order of the outputs an edge carries": [edge({ source: { node: "a", ports: ["out", "spec"] } }), edge({ source: { node: "a", ports: ["spec", "out"] } })],
    "the order of the variables": [pipeline(), pipeline({ variables: { y: { type: "string", default: "2" }, x: { type: "string", default: "1" } } })],
    "the order of a schema's keys": [first({ outputs: [{ name: "out", frontmatter: { s: { type: "string" }, ...VERDICT } as never }] }), first({ outputs: [{ name: "out", frontmatter: { ...VERDICT, s: { type: "string" } } as never }] })],
    "an output with its defaults written": [first({ outputs: [{ name: "out", port_type: "markdown", frontmatter: null as never }] }), first({})],
    "no model, no effort": [first({ model: null, effort: null }), first({})],
    "the same model and effort": [first({ model: "opus", effort: "max" }), first({ model: "opus", effort: "max" })],
  };
  const other: Record<string, [EditorPipelineDef, EditorPipelineDef]> = {
    "the name": [pipeline({ name: "Q" }), pipeline()],
    "a node": [pipeline({ nodes: [node("a")] }), pipeline()],
    "where an edge goes": [edge({ target: { node: "b", port: "task" }, mode: "manual" }), edge({})],
    "which outputs an edge carries": [edge({ source: { node: "a", ports: ["out", "spec"] } }), edge({ source: { node: "a", ports: ["out", "plan"] } })],
    "how many": [edge({ source: { node: "a", ports: ["out", "spec"] } }), edge({})],
    "an output's type": [first({ outputs: [{ name: "out", port_type: "image_list" }] }), first({})],
    "a model": [first({ model: "opus" }), first({ model: "haiku" })],
    "an effort": [first({ effort: "low" }), first({ effort: "high" })],
    "an effort gained": [first({}), first({ effort: "high" })],
    "a variable's value": [pipeline(), pipeline({ variables: { x: { type: "string", default: "1" }, y: { type: "string", default: "3" } } })],
  };
  const answers = (pairs: typeof same) => Object.fromEntries(Object.entries(pairs).map(([name, [a, b]]) => [name, pipelinesEquivalent(a, b) && pipelinesEquivalent(b, a)]));
  expect(answers(same)).toEqual(Object.fromEntries(Object.keys(same).map((name) => [name, true])));
  expect(answers(other)).toEqual(Object.fromEntries(Object.keys(other).map((name) => [name, false])));
});

it("a pipeline finds its copy by id, else by name, and a Run is asked once per version of the copy whether to follow it", () => {
  const PROMPTS = { a: "Plan." };
  const changed = pipeline({ nodes: [node("a")] });
  type Case = { on?: EditorPipelineDef; prompts?: Record<string, string>; libraryId?: string | null; library?: LibraryPipelineEntry[]; run?: string | null; answered?: string };
  table<Case, string>(
    {
      "no copy": [{ library: [kept({ id: "other", name: "Other" })] }, "outline"],
      "the same": [{}, "synced p"],
      "the same, written otherwise": [{ library: [kept({ yaml: '{ "name": "P" }' })] }, "synced p"],
      "a node less": [{ on: changed }, "diverged p, asks"],
      "the same, but in no Run": [{ on: changed, run: null }, "diverged p"],
      "a prompt edited": [{ prompts: { a: "Plan twice." } }, "diverged p, asks"],
      "a prompt the copy has not": [{ prompts: { ...PROMPTS, c: "New." } }, "diverged p, asks"],
      "a prompt left empty": [{ prompts: { ...PROMPTS, c: "" } }, "synced p"],
      "no prompt known": [{ prompts: undefined }, "diverged p, asks"],
      "found by its id under another name": [{ on: pipeline({ name: "Renamed" }), libraryId: "p" }, "diverged p, asks"],
      "its id before a namesake": [{ libraryId: "p", library: [kept({ id: "namesake" }), kept({ name: "Q" })] }, "synced p"],
      "its id gone: by name": [{ libraryId: "gone" }, "synced p"],
      "already asked for this version": [{ on: changed, answered: "v2" }, "diverged p"],
      "asked for the version before": [{ on: changed, answered: "v1" }, "diverged p, asks"],
    },
    (at) => {
      const { on = pipeline(), libraryId, library = [kept()], run = "r1", answered } = at;
      const prompts = "prompts" in at ? at.prompts : PROMPTS;
      const { state, entry } = renderHook(() => usePipelineLibraryState(on, library, libraryId, prompts)).result.current;
      const ask = shouldPromptLibraryUpdate({ runId: run ?? undefined, pipeline: on, prompts: prompts ?? {}, libraryId: libraryId ?? undefined }, library, answered);
      expect([entry, null]).toContain(ask);
      return `${state}${entry ? ` ${entry.id}` : ""}${ask ? ", asks" : ""}`;
    },
  );
  expect(renderHook(() => usePipelineLibraryState(null, [kept()])).result.current).toEqual({ state: "outline", entry: null });
});

it("the two libraries are read at the start and on demand; a failure keeps what is shown, a refusal of the nodes empties and says why", async () => {
  const nodes = later([KEPT]);
  const daemon = fakeDaemon({ "GET /library": nodes.answer, "GET /library/pipelines": [kept()] });
  const { result, unmount } = renderHook(() => ({ nodes: useLibrary(), pipelines: useLibraryPipelines() }));
  const seen = () => [result.current.nodes.entries.length, result.current.nodes.loading, result.current.nodes.refused, result.current.pipelines.entries.length, result.current.pipelines.loading];
  const states = [seen()];
  const look = async (gesture: () => void = () => {}) => {
    act(gesture);
    states.push(seen());
    await settle();
    states.push(seen());
  };
  await look();
  await look(() => nodes.release());
  const refresh = () => (void result.current.nodes.refresh(), void result.current.pipelines.refresh());
  daemon.on("GET /library", [KEPT, KEPT]);
  daemon.on("GET /library/pipelines", [kept(), kept(), kept()]);
  await look(refresh);
  daemon.on("GET /library", new Status(500));
  daemon.on("GET /library/pipelines", new Status(500));
  await look(refresh);
  daemon.on("GET /library", refusedWith("Only the team reads the library."));
  await look(refresh);
  daemon.on("GET /library", [KEPT]);
  await look(refresh);
  expect(states).toEqual([
    [0, false, null, 0, false],
    [0, false, null, 0, false],
    [0, false, null, 1, false],
    [0, false, null, 1, false],
    [1, false, null, 1, false],
    [1, true, null, 1, true],
    [2, false, null, 3, false],
    [2, true, null, 3, true],
    [2, false, null, 3, false],
    [2, true, null, 3, true],
    [0, false, "Only the team reads the library.", 3, false],
    [0, true, "Only the team reads the library.", 3, true],
    [1, false, null, 3, false],
  ]);
  unmount();

  // Refused at the start.
  daemon.on("GET /library", refusedWith("Only the team reads the library."));
  const refused = renderHook(() => useLibrary());
  await settle();
  expect([refused.result.current.entries, refused.result.current.refused]).toEqual([[], "Only the team reads the library."]);
  expect(daemon.unknown).toEqual([]);
});
