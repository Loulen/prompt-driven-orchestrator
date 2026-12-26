import "../test/yjsClock";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as Y from "yjs";
import type { DraftNotice } from "../shared/generated/DraftNotice";
import { GESTURES, review, TYPED } from "../test/gestures";
import { pipelineDaemon, type PipelineDaemon } from "../test/pipelineDaemon";
import { changes, docLines, flow, node, wire } from "../test/pipelineDoc";
import { refuse } from "../test/workspaceDaemon";
import type { EditorPipelineDef } from "./model/pipeline";
import { hasUnsavedWork, isTabLocked } from "./store/editState";
import { dismissDraftNotice, draftSessionOf, startDraftSessions } from "./store/draftSessions";
import { useEditStore } from "./store/editStore";

/** The draft of a pipeline, shared between the people who have it open (ADR-0088), over its socket. */

let daemon: PipelineDaemon;
let stop: () => void;
const store = () => useEditStore.getState();
const tab = (id = "flow") => store().openTabs.find((t) => t.id === id)!;
const wait = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const names = (p: EditorPipelineDef) => p.nodes.map((n) => `${n.id}:${n.name}`).join(" ");
/** What the daemon holds, in the words of the tab. */
const held = (id = "flow") => {
  const p = daemon.draft(id).pipeline();
  return docLines({ ...p, nodes: p.nodes.map((n) => ({ ...n, ...n.harnesses?.claude, harnesses: undefined })) });
};
const shown = (id = "flow") => docLines({ ...tab(id).pipeline, nodes: tab(id).pipeline.nodes.map((n) => ({ ...n, harnesses: undefined })) });
const line = () => {
  const { draft, dirty } = tab();
  if (!draft) return "no draft";
  const words = [draft.status, draft.synced && "synced", draft.canWrite ? "writes" : "reads", `me ${draft.connection}`, `${draft.participants.length} here`, `${draft.changes} changes`, dirty && "unsaved"];
  return [...words, draft.undoLabel && `Undo ${draft.undoLabel}`, draft.redoLabel && `Redo ${draft.redoLabel}`].filter(Boolean).join(", ");
};

async function open(pipeline = review(), prompts: Record<string, string> = { a: "Read." }) {
  daemon = pipelineDaemon({ flow: { pipeline, prompts }, other: flow([node("z")]) });
  await store().openPipeline("flow");
  await wait();
}

beforeEach(() => {
  vi.useFakeTimers({ now: Date.parse("2026-12-23T10:00:00Z") });
  vi.spyOn(Math, "random").mockReturnValue(1);
  stop = startDraftSessions(useEditStore);
});
afterEach(() => {
  stop();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  useEditStore.setState({ openTabs: [], activeTabId: null, selection: { kind: "none", id: null }, history: {}, tabSelections: {}, lastSavedAt: {}, pipelines: [], singleTabMode: false });
});

describe("a gesture in a shared draft", () => {
  it("reaches the daemon field by field, with a name; Undo and Redo do too", async () => {
    const labels: Record<string, string | null> = {};
    for (const [what, pipeline, gesture] of GESTURES) {
      await open(pipeline);
      const [before, saved] = [held(), shown()];
      expect(before, what).toEqual(saved);
      gesture(store());
      await wait();
      const after = shown();
      labels[what] = tab().draft!.undoLabel;
      expect(held(), what).toEqual(after);
      expect([tab().draft!.canUndo, tab().dirty], what).toEqual([after.join() !== saved.join(), after.join() !== saved.join()]);
      store().undo();
      await wait();
      expect([shown(), held(), tab().dirty], what).toEqual([saved, saved, false]);
      store().redo();
      await wait();
      expect([shown(), held(), tab().draft!.redoLabel], what).toEqual([after, after, null]);
      store().closeTab("flow");
    }
    expect(labels).toEqual({
      "add a node": "add node D",
      "rename a node: its edges hold by its id": "rename A to Drafter",
      "set a model and an effort": "edit model of A",
      "move several nodes at once, on whole pixels, one of them gone": "move 2 nodes",
      "move nothing": null,
      "delete a node apart": "delete node C",
      "delete a node of a loop: its edges and the loop go": "delete node B",
      "delete one node of a loop that still turns without it": "delete node C",
      "delete Start": null,
      "delete End": null,
      "duplicate Start": null,
      "duplicate End": null,
      "duplicate a node with all it says": "add node A copy",
      "duplicate a node without a name or a place": "add node a copy",
      "draw an edge": "add edge",
      "close a cycle: a loop of five laps, under the id the daemon gives it": "add edge",
      "close a cycle of three, in the order of the nodes": "add edge",
      "draw an edge from a node to itself": "add edge",
      "draw one more edge inside a loop": "add edge",
      "close a cycle through an old loop node, which has its own bound (#396)": "add edge",
      "set the condition of one edge": "edit edge",
      "delete an edge": "delete edge",
      "delete the last edge that closes a loop": "delete edge",
      "delete it from the inspector, which stays on its node (#339)": "delete edge",
      "delete an edge of a loop another edge still closes": "delete edge",
      "delete an edge with its labels: the next one does not take them (#845)": "delete edge",
      "bound a loop": "edit loop",
      "fan a node out over a list": "add loop",
      "fan out a node a loop already holds": null,
      "fan out nothing": null,
      "add a note": "add note",
      "add the first note": "add note",
      "write a note": "edit note",
      "move a note, on whole pixels": "edit note",
      "delete a note": "delete note",
      "name and number the pipeline": "edit pipeline name",
      "declare a variable": "edit pipeline variables",
      "ask for no prompt": "edit pipeline prompt_required",
      "wait for the started nodes": "edit pipeline wait_for_started_nodes",
      "wait for them no longer: the key goes": "edit pipeline wait_for_started_nodes",
      "take a grid of its own": "edit pipeline grid_size",
      "follow the reader's grid again: the key goes": "edit pipeline grid_size",
      "rename an output: its edges follow, and the input named after it": "rename output spec-v2",
      "rename an output into an input with its own name": "rename output report",
      "rename one of the outputs an edge carries: its condition follows (#843)": "rename output screens",
      "delete one of them: the edge stays": "delete output shots",
      "delete an output: the edges that carried only it go": "delete output shots",
      "put the outputs in another order: the edges stay": "rename output y",
      "rename an input": "rename input payload",
      "delete an input": "delete input extra",
    });
  });

  it("is taken back as in a tab of one's own: what is typed in one go, field by field", async () => {
    for (const [what, steps, undone] of TYPED) {
      await open();
      for (const [ms, gesture] of steps) {
        vi.advanceTimersByTime(ms);
        gesture(store());
      }
      const back = [];
      while (tab().draft!.canUndo) {
        const before = tab().pipeline;
        store().undo();
        back.push(changes(tab().pipeline, before).filter((l) => l.startsWith("+")).join(" ; "));
      }
      expect.soft(back, what).toEqual(undone);
      store().closeTab("flow");
    }
  });

  it("goes back fifty steps, the oldest forgotten", async () => {
    await open(flow());
    for (let i = 0; i < 52; i++) store().addNode(node(`n${i}`));
    for (let i = 0; i < 60; i++) store().undo();
    expect(names(tab().pipeline)).toBe("n0:N0 n1:N1");
  });

  it("lands on an edge whose route went through two equal points (CORE-435)", async () => {
    const at = (x: number, y: number) => ({ x, y });
    await open(flow([node("a"), node("b")], [wire("a.out>b.in", { mode: "manual", waypoints: [at(0, 40), at(80, 40), at(80, 80)] })]));
    const steps = [{ waypoints: [at(0, 40), at(0, 40), at(80, 80)] }, { waypoints: [at(0, 40), at(40, 40), at(80, 80)] }, { when: { approved: { eq: false } } }, { source: { node: "a", ports: ["out", "notes"] } }];
    for (const step of steps) {
      store().updateEdge(0, step as never);
      await wait();
      expect(held()).toEqual(shown());
    }
    expect(held().at(-1)).toBe(`a.out+notes>b.in {"mode":"manual","waypoints":[{"x":0,"y":40},{"x":40,"y":40},{"x":80,"y":80}],"when":{"approved":{"eq":false}}}`);
  });
});

describe("two people in one draft", () => {
  it("both keep what they change at once, and each takes back only their own", async () => {
    await open();
    // Of two writes of one field, the page's would win: it must write only what it changed.
    daemon.draft("flow").doc.clientID = 1;
    daemon.down(true);
    store().updateNode("a", { name: "Drafter" });
    store().updateNode("b", { interactive: true });
    // Meanwhile someone moves the same node, names the other, and adds one in front.
    daemon.draft("flow").node("a", "view", { x: 400, y: 100 });
    daemon.draft("flow").node("b", "name", "Critic");
    daemon.draft("flow").change((pipeline) => {
      (pipeline.get("nodes") as Y.Array<unknown>).insert(0, [new Y.Map(Object.entries({ id: "z", name: "Z", type: "agent", interactive: false, inputs: new Y.Array(), outputs: new Y.Array() }))]);
    });
    daemon.down(false);
    await wait(2000);
    expect(shown()).toEqual(held());
    expect(shown().slice(3)).toEqual([
      "z agent Z",
      "start start Start @0,0 out prompt",
      "a agent Drafter @400,100 out out",
      "b agent Critic @0,0 out out interactive",
      "c agent C @300,300 out out",
      "end end End @0,0 in result",
      "start.prompt>a.prompt",
      "a.out>b.in",
      "b.out>a.in",
      "b.out>end.result",
      `loop review bounded a,b {"max_iter":3}`,
      `note n1 @1,2 "hi"`,
    ]);
    store().undo();
    store().undo();
    await wait();
    expect(shown()).toEqual(held());
    expect(shown().slice(3)).toEqual([
      "z agent Z",
      "start start Start @0,0 out prompt",
      "a agent A @400,100 out out",
      "b agent Critic @0,0 out out",
      "c agent C @300,300 out out",
      "end end End @0,0 in result",
      "start.prompt>a.prompt",
      "a.out>b.in",
      "b.out>a.in",
      "b.out>end.result",
      `loop review bounded a,b {"max_iter":3}`,
      `note n1 @1,2 "hi"`,
    ]);
  });

  it("keep a name given to one node while the node before it is deleted", async () => {
    await open();
    daemon.down(true);
    store().deleteNode("b");
    daemon.draft("flow").node("c", "name", "Critic");
    daemon.down(false);
    await wait(2000);
    expect([names(tab().pipeline), names(daemon.draft("flow").pipeline())]).toEqual(["start:Start a:A c:Critic end:End", "start:Start a:A c:Critic end:End"]);
  });

  it("both keep what they change inside one thing the page has just put there", async () => {
    await open();
    const choice = (model: string) => store().updateNode("a", { agent_choice: { mode: "custom", harness: "claude", model } });
    choice("opus");
    await wait();
    daemon.down(true);
    choice("haiku");
    daemon.draft("flow").change((pipeline) => {
      const a = (pipeline.get("nodes") as Y.Array<Y.Map<unknown>>).toArray().find((n) => n.get("id") === "a")!;
      (a.get("agent_choice") as Y.Map<unknown>).set("effort", "high");
    });
    daemon.down(false);
    await wait(2000);
    const kept = { mode: "custom", harness: "claude", model: "haiku", effort: "high" };
    expect([store().openTabs[0], { pipeline: daemon.draft("flow").pipeline() }].map((d) => d.pipeline.nodes.find((n) => n.id === "a")!.agent_choice)).toEqual([kept, kept]);
  });

  it("both keep what they add to a list the page has just put there", async () => {
    await open();
    const skill = (id: string) => ({ id, name: id });
    store().updateNode("a", { skills: [skill("tdd")] });
    await wait();
    daemon.down(true);
    store().updateNode("a", { skills: [skill("tdd"), skill("mine")] });
    daemon.draft("flow").change((pipeline) => {
      const a = (pipeline.get("nodes") as Y.Array<Y.Map<unknown>>).toArray().find((n) => n.get("id") === "a")!;
      (a.get("skills") as Y.Array<unknown>).push([new Y.Map(Object.entries(skill("theirs")))]);
    });
    daemon.down(false);
    await wait(2000);
    const skills = [tab().pipeline, daemon.draft("flow").pipeline()].map((p) => p.nodes.find((n) => n.id === "a")!.skills!.map((s) => s.id).sort());
    expect(skills).toEqual([["mine", "tdd", "theirs"], ["mine", "tdd", "theirs"]]);
  });

  it("end on the same words when they change the same field", async () => {
    await open();
    daemon.down(true);
    store().updatePipelineMeta({ name: "mine" });
    daemon.draft("flow").change((pipeline) => pipeline.set("name", "theirs"));
    daemon.down(false);
    await wait(2000);
    expect(tab().pipeline.name).toBe(daemon.draft("flow").pipeline().name);
  });

  it("type in one prompt, and in one that did not exist yet", async () => {
    await open(review(), { a: "Read the task." });
    // Opened for typing: a text of its own for the daemon, no prompt for the tab.
    draftSessionOf("flow")!.openPrompt("b");
    draftSessionOf("flow")!.openPrompt("a");
    await wait();
    daemon.draft("flow").node("c", "name", "Closer");
    expect([daemon.draft("flow").prompts(), tab().prompts]).toEqual([{ a: "Read the task.", b: "" }, { a: "Read the task." }]);
    daemon.down(true);
    store().updatePrompt("a", "Please read the task.");
    store().updatePrompt("b", "Review.");
    daemon.draft("flow").change((_, prompts) => {
      (prompts.get("a") as Y.Text).insert(14, " Be short.");
      (prompts.get("b") as Y.Text).insert(0, "Now: ");
    });
    daemon.down(false);
    await wait(2000);
    expect([tab().prompts.a, tab().prompts]).toEqual(["Please read the task. Be short.", daemon.draft("flow").prompts()]);
    expect([...tab().prompts.b].sort().join("")).toBe([..."Now: Review."].sort().join(""));
    // A prompt is no part of Undo; one somebody clears is empty, one removed is gone.
    expect(tab().draft!.canUndo).toBe(false);
    daemon.draft("flow").change((_, prompts) => {
      (prompts.get("a") as Y.Text).delete(0, 100);
      prompts.delete("b");
    });
    expect(tab().prompts).toEqual({ a: "" });
  });

  it("know what the other selected, on the tab in front only", async () => {
    await open();
    const { presence } = daemon.draft("flow");
    const said = () => presence.splice(0).map((p) => (p as { selection: { kind: string; id: string } | null }).selection).map((s) => (s ? `${s.kind} ${s.id}` : "nothing"));
    expect(said()).toEqual(["nothing"]);
    const pick = store().setSelection;
    pick({ kind: "node", id: "b" });
    pick({ kind: "node", id: "b" });
    pick({ kind: "edge", id: null, edgeIndex: 2 });
    pick({ kind: "region", id: null, regionId: "review" });
    pick({ kind: "note", id: null, noteId: "n1" });
    pick({ kind: "run", id: null });
    expect(said()).toEqual(["node b", "edge 2", "region review", "note n1", "nothing"]);
    pick({ kind: "node", id: "b" });
    await store().openPipeline("other");
    await wait();
    store().setSelection({ kind: "node", id: "z" });
    expect(said()).toEqual(["node b", "nothing"]);
    expect(daemon.draft("other").presence.at(-1)).toEqual({ selection: { kind: "node", id: "z" }, typing: null });
    store().setActiveTab("flow");
    expect(said()).toEqual(["node b"]);
  });

  it("lose an edge selected by its place once the edges move, and only then", async () => {
    await open();
    const edges = (pipeline: Y.Map<unknown>) => pipeline.get("edges") as Y.Array<unknown>;
    store().setSelection({ kind: "edge", id: null, edgeIndex: 2 });
    daemon.draft("flow").node("a", "name", "Drafter");
    expect(store().selection.edgeIndex).toBe(2);
    daemon.draft("flow").change((pipeline) => edges(pipeline).delete(0));
    expect(store().selection).toEqual({ kind: "none", id: null });
    store().setSelection({ kind: "node", id: "a" });
    daemon.draft("flow").change((pipeline) => edges(pipeline).delete(0));
    expect(store().selection).toEqual({ kind: "node", id: "a" });
  });
});

it("a version restored is a step of its own, however close to the change before", async () => {
  daemon = pipelineDaemon({ flow: { pipeline: review(), prompts: {}, versions: [{ number: 1, title: "First", pipeline: flow([node("z")]), prompts: {}, saved_at: "2026-12-01T10:00:00Z" }] } });
  await store().openPipeline("flow");
  await wait();
  const before = names(tab().pipeline);
  store().updateNode("a", { name: "Drafter" });
  const restored = store().restoreVersion("flow", 1);
  await wait();
  await restored;
  expect(names(tab().pipeline)).toBe("z:Z");
  store().undo();
  expect(names(tab().pipeline)).toBe(before.replace("a:A", "a:Drafter"));
});

it("a version restored reaches the daemon whole, its nodes in another order, new ones among them", async () => {
  const now = review();
  const [first, ...others] = now.nodes;
  const old = { ...now, nodes: [node("x"), first, node("y"), ...others.reverse(), node("z")] };
  daemon = pipelineDaemon({ flow: { pipeline: now, prompts: {}, versions: [{ number: 1, title: "First", pipeline: old, prompts: {}, saved_at: "2026-12-01T10:00:00Z" }] } });
  await store().openPipeline("flow");
  await wait();
  const restored = store().restoreVersion("flow", 1);
  await wait();
  await restored;
  await wait(2000);
  expect(names(daemon.draft("flow").pipeline())).toBe(names(old));
});

it("a wire keeps its name in Undo, its ends set right after", async () => {
  await open(flow([node("a"), node("b")]));
  store().addEdge(wire("a.out>b.in"));
  store().updateEdge(0, { target_side: "top" }, { track: false });
  expect(tab().draft!.undoLabel).toBe("add edge");
  // A gesture that changes nothing leaves the step before it its name, whatever others did since.
  await wait(1000);
  daemon.draft("flow").node("b", "name", "Critic");
  await wait();
  store().updateNode("a", { name: "A" });
  await wait();
  expect([tab().draft!.undoLabel, names(tab().pipeline)]).toEqual(["add edge", "a:A b:Critic"]);
});

it("tells apart two bends of a wire at the same place", async () => {
  const bends = (...xs: number[]) => ({ mode: "manual" as const, waypoints: xs.map((x) => ({ x, y: 300 })) });
  await open(flow([node("a"), node("b")], [wire("a.out>b.in", bends(200, 200, 500))]));
  for (const xs of [[200, 260, 500], [200, 200, 500], [140, 200, 500], [200, 500], [200, 200, 500]]) {
    store().updateEdge(0, bends(...xs));
    await wait(1000);
    expect([held(), xs]).toEqual([shown(), xs]);
  }
});

describe("the draft of a tab", () => {
  it("takes no edit before it arrives, then says who is there and what is left to save", async () => {
    daemon = pipelineDaemon({ flow: { pipeline: review(), prompts: {} } });
    daemon.draft("flow").participants = [{ connection: "8" }];
    daemon.draft("flow").node("a", "name", "Drafter");
    await store().openPipeline("flow");
    expect([line(), isTabLocked(tab()), names(tab().pipeline)]).toEqual(["connecting, reads, me null, 0 here, 0 changes", true, "start:Start a:A b:B c:C end:End"]);
    await wait();
    expect([line(), isTabLocked(tab()), names(tab().pipeline)]).toEqual(["live, synced, writes, me 1, 2 here, 1 changes, unsaved", false, "start:Start a:Drafter b:B c:C end:End"]);
    store().updateNode("b", { name: "Critic" });
    await wait();
    expect(line()).toBe("live, synced, writes, me 1, 2 here, 2 changes, unsaved, Undo rename B to Critic");
    store().undo();
    await wait();
    expect(line()).toEqual("live, synced, writes, me 1, 2 here, 1 changes, unsaved, Redo rename B to Critic");
  });

  it("reads only, for a person who may not change the pipeline", async () => {
    daemon = pipelineDaemon({ flow: review() });
    daemon.options.canWrite = false;
    await store().openPipeline("flow");
    await wait();
    store().updateNode("a", { name: "Drafter" });
    store().updatePrompt("a", "new");
    store().undo();
    draftSessionOf("flow")!.openPrompt("a");
    await wait();
    daemon.draft("flow").node("b", "name", "Critic");
    expect([line(), names(tab().pipeline), daemon.draft("flow").updates, daemon.draft("flow").prompts()]).toEqual(["live, synced, reads, me 1, 1 here, 1 changes, unsaved", "start:Start a:A b:Critic c:C end:End", 0, {  }]);
  });

  it("keeps the changes made while the daemon is away, and sends them when it is back", async () => {
    await open();
    expect(hasUnsavedWork(tab())).toBe(false);
    // The file written elsewhere comes with the draft: the tab does not read it.
    daemon.sent(/./);
    await store().reloadPipeline("flow");
    expect(daemon.sent(/./)).toEqual([]);
    store().updateNode("a", { name: "Drafter" });
    await wait();
    expect([tab().dirty, hasUnsavedWork(tab())]).toEqual([true, false]);
    daemon.down(true);
    store().updateNode("b", { name: "Critic" });
    expect([line(), hasUnsavedWork(tab()), names(daemon.draft("flow").pipeline())]).toEqual(["offline, synced, writes, me 1, 1 here, 1 changes, unsaved, Undo rename B to Critic", true, "start:Start a:Drafter b:B c:C end:End"]);
    daemon.down(false);
    await wait(2000);
    expect([line(), hasUnsavedWork(tab()), names(daemon.draft("flow").pipeline())]).toEqual(["live, synced, writes, me 2, 1 here, 2 changes, unsaved, Undo rename B to Critic", false, "start:Start a:Drafter b:Critic c:C end:End"]);
  });

  it("stays open while both sides beat, and drops its copy when the draft was started again", async () => {
    await open();
    await wait(60_000);
    expect(line()).toContain("live");
    store().updateNode("a", { name: "Drafter" });
    await wait();
    daemon.down(true);
    // The daemon starts again from the file: another history, not to be merged with this one.
    const sockets = daemon.draft("flow").sockets;
    daemon.down(false);
    await wait(2000);
    const fresh = new Y.Doc();
    fresh.transact(() => {
      fresh.getMap("pipeline").set("name", "started again");
      fresh.getMap("pipeline").set("nodes", new Y.Array());
      fresh.getMap("pipeline").set("edges", new Y.Array());
    });
    const [socket] = sockets;
    socket.heard = (data) => {
      if (typeof data !== "string" && data[0] === 0) socket.tell(Uint8Array.from([1, ...Y.encodeStateAsUpdate(fresh, data.slice(1))]));
    };
    socket.tell({ type: "welcome", connection: "9", generation: "g2", can_write: true });
    expect(docLines(tab().pipeline)).toEqual([`name: "started again"`]);
    store().undo();
    expect(docLines(tab().pipeline)).toEqual([`name: "started again"`]);
  });

  it("follows a rename, reads once the pipeline is gone, and edits alone when it cannot open", async () => {
    await open();
    store().updateNode("a", { name: "Drafter" });
    await wait();
    store().setSelection({ kind: "node", id: "b" });
    daemon.pipelines.set("shipping", { ...daemon.pipelines.get("flow")!, pipeline: { ...tab().pipeline, name: "shipping" } });
    daemon.draft("flow").tell({ type: "moved", to: "shipping" });
    await wait();
    expect([store().openTabs.map((t) => t.id), store().activeTabId, store().selection.id, store().pipelines.length, daemon.draft("flow").sockets.size, daemon.draft("shipping").sockets.size]).toEqual([["shipping"], "shipping", "b", 3, 0, 1]);
    daemon.draft("shipping").tell({ type: "removed" });
    store().updateNode("a", { name: "too late" });
    await wait(40_000);
    expect([tab("shipping").draft!.status, isTabLocked(tab("shipping")), names(tab("shipping").pipeline), daemon.draft("shipping").sockets.size]).toEqual(["offline", true, "start:Start a:Drafter b:B c:C end:End", 0]);

    await store().openPipeline("other");
    await wait();
    daemon.draft("other").tell({ type: "unavailable", message: "the file no longer reads" });
    store().updateNode("z", { name: "Alone" });
    await wait(40_000);
    expect([tab("other").draft, names(tab("other").pipeline), tab("other").dirty, daemon.draft("other").sockets.size]).toEqual([undefined, "z:Alone", true, 0]);
    // Closed then opened again, it tries once more.
    store().closeTab("other");
    await store().openPipeline("other");
    await wait();
    expect([tab("other").draft!.synced, daemon.draft("other").sockets.size]).toEqual([true, 1]);
  });

  it("belongs to a pipeline's tab, not to a Run's nor to a version, and closes with it", async () => {
    daemon = pipelineDaemon({ flow: review() }, { r1: review() });
    await store().openRunPipeline("r1");
    await store().openPipelineVersion("flow", 1);
    await store().openPipeline("flow");
    await wait();
    expect(store().openTabs.map((t) => [t.id, t.draft?.synced, daemon.draft("flow").sockets.size])).toEqual([["__run__r1", undefined, 1], ["__version__flow@1", undefined, 1], ["flow", true, 1]]);
    store().closeTab("flow");
    expect(daemon.draft("flow").sockets.size).toBe(0);
    await store().openPipeline("flow");
    await wait();
    stop();
    expect(daemon.draft("flow").sockets.size).toBe(0);
  });
});

describe("a draft saved", () => {
  const external = (number: number): DraftNotice => ({ kind: "external_edit", file: "flow.yaml", version: { number, title: "external edit" }, fields: [] });
  const notices = () => tab().draft!.notices.map(({ notice }) => (notice.kind === "external_edit" ? notice.version.number : notice.fields.join("+")));

  it("is the version the window names, with what the draft held", async () => {
    await open();
    store().updateNode("a", { model: "opus" });
    store().updatePrompt("b", "Review.");
    await wait();
    daemon.sent();
    await store().save("flow", { new_version: true, title: "First", keep_old: true });
    await wait();
    const [put] = daemon.sent().map((l) => JSON.parse(l.slice(l.indexOf("{"))));
    expect([put.version, put.prompts, put.draft.prompts, put.draft.pipeline.nodes[1].harnesses]).toEqual([{ new_version: true, title: "First", keep_old: true }, { a: "Read.", b: "Review." }, { a: "Read.", b: "Review." }, { claude: { model: "opus" } }]);
    expect([line(), store().lastSavedAt.flow, store().pipelines.map((p) => `${p.id} v${p.version!.number} ${p.version!.title}`)]).toEqual(["live, synced, writes, me 1, 1 here, 0 changes, Undo edit model of A", 1798020000000, ["flow v2 First", "other v1 v1", "flow-v1 v1 v1"]]);
    expect(tab().pipeline.nodes[1].model).toBe("opus");
  });

  it("leaves unsaved what came from elsewhere, and only that", async () => {
    const save = () => store().save("flow", { new_version: true, keep_old: false });
    const outside = () => daemon.outside("flow", ["name of b"], (file) => (file.pipeline.nodes.find((n) => n.id === "b")!.name = "Reviewer"));
    const tabs = () => store().openTabs.map((t) => [t.id, t.dirty, store().lastSavedAt[t.id] > 0]);
    const edited = async () => {
      for (const { id } of store().openTabs) store().closeTab(id);
      await open();
      store().updateNode("a", { model: "opus" });
      await wait();
    };
    // The Save finds a change made outside PDO: it lands in the draft, not in the version saved.
    await edited();
    outside();
    expect((await save())!.version).toEqual({ number: 3, title: "v3" });
    expect([line(), notices(), names(tab().pipeline), names(daemon.pipelines.get("flow")!.pipeline)]).toEqual(["live, synced, writes, me 1, 1 here, 1 changes, unsaved, Undo edit model of A", [2], "start:Start a:A b:Reviewer c:C end:End", "start:Start a:A b:B c:C end:End"]);
    await save();
    expect([line(), names(daemon.pipelines.get("flow")!.pipeline)]).toEqual(["live, synced, writes, me 1, 1 here, 0 changes, Undo edit model of A", "start:Start a:A b:Reviewer c:C end:End"]);
    // The count of a draft that lost its socket is the one from before the Save.
    await edited();
    daemon.down(true);
    await save();
    expect(line()).toBe("offline, synced, writes, me 1, 1 here, 1 changes, Undo edit model of A");
    // Renamed by the Save, the tab is the one of the new name, whichever comes first: the daemon's answer or its « moved ».
    await edited();
    store().updatePipelineMeta({ name: "stream" });
    outside();
    await save();
    await wait();
    expect([tabs(), tab("stream").draft!.changes]).toEqual([[["stream", true, true]], 1]);
    await edited();
    daemon.on("PUT /pipelines/flow", () => {
      daemon.pipelines.set("stream", daemon.pipelines.get("flow")!);
      daemon.draft("flow").node("b", "name", "Reviewer");
      return { ok: true, id: "stream", version: { number: 3, title: "v3" } };
    });
    await save();
    expect(tabs()).toEqual([["stream", true, true]]);
  });

  it("takes the notices of what it now holds away, not one heard meanwhile", async () => {
    await open();
    const { tell } = daemon.draft("flow");
    for (const n of [2, 3, 4, 5]) daemon.draft("flow").tell({ type: "notice", notice: external(n) });
    expect(notices()).toEqual([3, 4, 5]);
    dismissDraftNotice("flow", tab().draft!.notices[0].id);
    dismissDraftNotice("elsewhere", 1);
    expect(notices()).toEqual([4, 5]);
    daemon.on("PUT /pipelines/flow", refuse("disk full", 500));
    await store().save("flow", { new_version: true, keep_old: false });
    expect([notices(), tab().saveError]).toEqual([[4, 5], { message: "disk full", line: undefined }]);
    // The version asked for was not made: its tab asks before it closes.
    expect(hasUnsavedWork(tab())).toBe(true);
    daemon.on("PUT /pipelines/flow", () => {
      tell.call(daemon.draft("flow"), { type: "notice", notice: external(6) });
      return { ok: true, id: "flow", version: { number: 7, title: "v7" } };
    });
    await store().save("flow", { new_version: true, keep_old: false });
    expect([notices(), tab().saveError]).toEqual([[6], undefined]);
    daemon.on("PUT /pipelines/flow", undefined);
    await store().save("flow", { new_version: true, keep_old: false });
    expect(notices()).toEqual([]);
  });

  it("puts the writes of one hand on one line", async () => {
    await open();
    const wrote = (id: string, ...fields: string[]) =>
      daemon.draft("flow").tell({ type: "notice", notice: { kind: "command_line", actor: { kind: "identified", namespace: "t", id }, display: null, fields } });
    wrote("alice", "name of a", "edge a → b");
    wrote("bob", "name of b");
    wrote("alice", "prompt of a", "edge a → b removed", "name of a");
    expect(notices()).toEqual(["name of b", "name of a+prompt of a+edge a → b removed"]);
    wrote("alice", "edge a → b", "new node x", "name of x");
    wrote("alice", "node x removed");
    expect(notices()).toEqual(["name of b", "name of a+prompt of a+edge a → b+node x removed"]);
  });
});
