import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EDGES, GESTURES, LOOPS_AND_NOTES, NODES, PIPELINE, PORTS, review, TYPED, type Gesture } from "../test/gestures";
import { changes, docLines, flow, node } from "../test/pipelineDoc";
import type { EditorNodeDef, EditorPipelineDef } from "./model/pipeline";
import { INITIAL_DRAFT_STATE } from "./store/draftSession";
import type { EditState, OpenPipeline, Selection } from "./store/editState";
import { useEditStore } from "./store/editStore";

/** The gestures of the editor on the document, by the lines they change, and what Undo makes of each. */

const store = () => useEditStore.getState();
const doc = () => store().openTabs[0].pipeline;
const past = () => store().history.flow?.past.length ?? 0;
const said = ({ kind, id, edgeIndex, regionId, noteId }: Selection) => [kind, id ?? edgeIndex ?? regionId ?? noteId].filter((x) => x != null).join(" ");
/** What a gesture writes over in place would be lost by Undo: nothing held may be. */
const frozen = <T>(value: T): T => {
  if (value && typeof value === "object") Object.values(Object.freeze(value)).forEach(frozen);
  return value;
};
const open = (pipeline: EditorPipelineDef, over: Partial<OpenPipeline> = {}) =>
  useEditStore.setState({
    openTabs: [{ id: "flow", scope: "instance", pipeline: frozen(pipeline), prompts: { a: "Read." }, diagnostics: [], dirty: false, externalDirty: false, ...over }],
    activeTabId: "flow",
    selection: { kind: "node", id: "a" },
    history: {},
  });

/** A node made by a gesture has an id of its own. */
const named = (lines: string[]) => lines.map((l) => l.replace(/^\+ [\w-]{8} /, "+ <new> "));

/** Plays `gesture`: the selection it leaves, then the lines it changed. Undo and Redo go there and back. */
function play(what: string, pipeline: EditorPipelineDef, gesture: Gesture) {
  open(pipeline);
  gesture(store());
  const after = doc();
  if (after === pipeline) {
    expect([store().openTabs[0].dirty, past(), said(store().selection)], what).toEqual([false, 0, "node a"]);
    return [];
  }
  const [diff, selected] = [changes(pipeline, after), said(store().selection)];
  expect([store().openTabs[0].dirty, past()], what).toEqual([true, 1]);
  store().undo();
  expect([doc() === pipeline, said(store().selection)], what).toEqual([true, "none"]);
  store().setSelection({ kind: "node", id: "a" });
  store().redo();
  expect([doc() === after, said(store().selection)], what).toEqual([true, "none"]);
  return [selected, ...named(diff)];
}

beforeEach(() => vi.useFakeTimers({ now: Date.parse("2026-12-23T10:00:00Z") }));
afterEach(() => {
  vi.useRealTimers();
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null }, history: {}, tabSelections: {} });
});

describe("a gesture on the document", () => {
  it.each([
    ["the nodes", NODES],
    ["the edges, and the loops they close", EDGES],
    ["the loops and the notes", LOOPS_AND_NOTES],
    ["the pipeline itself", PIPELINE],
    ["the outputs and inputs, which the edges follow", PORTS],
  ])("changes %s, and nothing else", (_, rows) => {
    for (const [what, pipeline, gesture, then] of rows) expect.soft(play(what, pipeline, gesture), what).toEqual(then);
  });

  it("changes nothing in a tab that only reads: a followed Run, a version, a draft not there yet or read only", () => {
    const draft = { ...INITIAL_DRAFT_STATE, synced: true, canWrite: true };
    const reading: Partial<OpenPipeline>[] = [
      { runId: "r1" },
      { version: { pipelineId: "flow", number: 1, title: "v1", author: null, savedAt: "" } },
      { draft: { ...draft, synced: false } },
      { draft: { ...draft, canWrite: false } },
    ];
    const gestures = [...GESTURES.map(([what, pipeline, gesture]) => [what, pipeline, gesture] as const), ["write a prompt", review(), (s: EditState) => s.updatePrompt("a", "new")] as const];
    for (const over of reading)
      for (const [what, pipeline, gesture] of gestures) {
        open(pipeline, over);
        const tab = store().openTabs[0];
        gesture(store());
        store().undo();
        store().redo();
        expect([what, store().openTabs[0] === tab, past()]).toEqual([what, true, 0]);
      }
    // A Run edited for itself takes them.
    open(review(), { runId: "r1", runEditing: true });
    store().addNode(node("d"));
    expect([doc().nodes.length, past()]).toEqual([6, 1]);
  });

  it("gives each copy an id of its own, and all the rest of the node", () => {
    open(review());
    const ports = { inputs: [{ name: "brief", port_type: "image_list" }], outputs: [{ name: "out", port_type: "image_list" }] } satisfies Partial<EditorNodeDef>;
    store().updateNode("a", ports);
    store().duplicateNode("a");
    store().duplicateNode("a");
    const ids = doc().nodes.map((n: EditorNodeDef) => n.id);
    expect([new Set(ids).size, ids.slice(5).map((id) => id.length)]).toEqual([7, [8, 8]]);
    expect(doc().nodes[5]).toMatchObject(ports);
  });

  it("does nothing without a tab in front", () => {
    open(review());
    useEditStore.setState({ activeTabId: null });
    const tabs = store().openTabs;
    for (const [, , gesture] of GESTURES) gesture(store());
    store().undo();
    store().redo();
    expect([store().openTabs === tabs, past()]).toEqual([true, 0]);
  });
});

describe("Undo", () => {
  /** Plays gestures, `[ms after the one before, gesture]`, and says what each Undo gives back. */
  const back = (...steps: [number, Gesture][]) => {
    open(review());
    const shown = [];
    for (const [wait, gesture] of steps) {
      vi.advanceTimersByTime(wait);
      gesture(store());
    }
    while (past() > 0) {
      const before = doc();
      store().undo();
      shown.push(changes(doc(), before).filter((l) => l.startsWith("+")).join(" ; "));
    }
    return shown;
  };

  it("takes back what is typed in one go, field by field", () => {
    for (const [what, steps, undone] of TYPED) expect.soft(back(...steps), what).toEqual(undone);
  });

  it("starts afresh after an Undo, which a new gesture leaves nothing to redo of", () => {
    open(review());
    store().redo();
    expect(doc().name).toBe(review().name);
    store().updatePipelineMeta({ name: "first" });
    store().undo();
    vi.advanceTimersByTime(100);
    store().updatePipelineMeta({ name: "second" });
    store().redo();
    expect([past(), store().history.flow.future, doc().name]).toEqual([1, [], "second"]);
    // Typed on after a Redo: a step of its own too.
    store().undo();
    store().redo();
    store().updatePipelineMeta({ name: "third" });
    store().undo();
    expect(doc().name).toBe("second");
  });

  it("goes back fifty steps, the oldest forgotten, and stops there", () => {
    open(flow());
    for (let i = 0; i < 52; i++) store().addNode(node(`n${i}`));
    for (let i = 0; i < 60; i++) store().undo();
    expect(docLines(doc()).slice(3)).toEqual(["n0 agent N0 @0,0 out out", "n1 agent N1 @0,0 out out"]);
    for (let i = 0; i < 60; i++) store().redo();
    expect(doc().nodes).toHaveLength(52);
  });

  it("leaves the prompts as typed: they are no part of it", () => {
    open(review());
    store().updatePrompt("a", "Read the task.");
    store().updatePrompt("b", "Review.");
    expect([past(), store().openTabs[0].dirty, store().openTabs[0].prompts]).toEqual([0, true, { a: "Read the task.", b: "Review." }]);
    store().addNode(node("d"));
    store().undo();
    expect(store().openTabs[0].prompts).toEqual({ a: "Read the task.", b: "Review." });
  });
});
