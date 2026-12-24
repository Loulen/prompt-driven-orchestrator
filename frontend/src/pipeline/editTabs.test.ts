import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pipelineDaemon, type PipelineDaemon } from "../test/pipelineDaemon";
import { changes, docLines, end, flow, node, start, wire } from "../test/pipelineDoc";
import { held as holding, Refusal, refuse } from "../test/workspaceDaemon";
import type { EditorPipelineDef } from "./model/pipeline";
import type { Selection } from "./store/editState";
import { useEditStore } from "./store/editStore";

/** The tabs of the editor and what is written on disk: opening, closing, saving, renaming, editing a Run. */

let daemon: PipelineDaemon;
const store = () => useEditStore.getState();
const tab = (id: string) => store().openTabs.find((t) => t.id === id)!;
const wait = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
/** The tabs in order, `[in front]`, `*` for unsaved work, then what is selected. */
const tabs = () => {
  const { openTabs, activeTabId, selection: s } = store();
  const line = openTabs.map((t) => `${t.id}${t.dirty ? "*" : ""}`).map((t, i) => (openTabs[i].id === activeTabId ? `[${t}]` : t));
  const picked = s.id ?? s.edgeIndex ?? s.regionId ?? s.noteId;
  return [...line, ...(s.kind === "none" ? [] : [`| ${s.kind}${picked == null ? "" : ` ${picked}`}`])].join(" ");
};
const past = () => Object.fromEntries(Object.entries(store().history).map(([id, h]) => [id, h.past.length]));
const rename = (id: string, name: string) => store().updateNode(id, { name });
/** What was called, without what was sent. */
const calls = (only?: RegExp) => daemon.sent(only).map((l) => l.split(" ").slice(0, 2).join(" "));
const nodeNames = (p: EditorPipelineDef) => p.nodes.map((n) => n.name).join(" ");
const openAll = async (...ids: string[]) => {
  for (const id of ids) await store().openPipeline(id);
};

const one = (id: string, over: Partial<EditorPipelineDef> = {}) => flow([start(), node(id), end()], [`start.prompt>${id}.prompt`, `${id}.out>end.result`], over);
const CLEAN = {
  openTabs: [], activeTabId: null, selection: { kind: "none", id: null } as Selection, history: {}, tabSelections: {}, lastSavedAt: {},
  pipelines: [], pipelinesRefused: null, singleTabMode: false, pendingSingleTab: null, lastRekey: null, saveVersionFor: null,
};

beforeEach(() => {
  vi.useFakeTimers({ now: Date.parse("2026-12-23T10:00:00Z") });
  localStorage.clear();
  useEditStore.setState(CLEAN);
  daemon = pipelineDaemon({ x: one("a", { name: "x" }), y: one("b", { name: "y" }), z: one("c", { name: "z" }) }, { r1: one("a", { name: "x" }), r2: one("b", { name: "y" }) });
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
  useEditStore.setState(CLEAN);
});

describe("opening", () => {
  it("puts each pipeline, Run and version in a tab of its own, in front, once", async () => {
    const reads = () => calls(/pipeline/);
    await openAll("x", "y");
    await store().openRunPipeline("r1");
    await store().openPipelineVersion("x", 1);
    expect([tabs(), reads()]).toEqual(["x y __run__r1 [__version__x@1]", ["GET /pipelines/x", "GET /pipelines/y", "GET /runs/r1/pipeline", "GET /pipelines/x/versions/1"]]);
    // Asked again: brought back, not read again.
    await openAll("x");
    await store().openRunPipeline("r1");
    await store().openPipelineVersion("x", 1);
    store().setActiveTab("y");
    expect([tabs(), reads()]).toEqual(["x [y] __run__r1 __version__x@1", []]);
    // Gone, or refused: nothing opens.
    await openAll("nowhere");
    await store().openRunPipeline("r9");
    await store().openPipelineVersion("x", 9);
    expect(tabs()).toEqual("x [y] __run__r1 __version__x@1");
    expect([tab("__run__r1"), tab("__version__x@1")].map(({ scope, runId, version, dirty }) => ({ scope, runId, version, dirty }))).toEqual([
      { scope: "run", runId: "r1", version: undefined, dirty: false },
      { scope: "instance", runId: undefined, version: { pipelineId: "x", number: 1, title: "v1", author: null, savedAt: "2026-10-14T10:00:00Z" }, dirty: false },
    ]);
  });

  it.each([false, true])("twice before the first answers gives one tab, with what was typed in it (one tab at a time: %s)", async (singleTabMode) => {
    useEditStore.setState({ singleTabMode });
    const late = holding({ id: "x", scope: "instance", pipeline: one("a", { name: "x" }), prompts: {}, diagnostics: [] });
    const first = store().openPipeline("x");
    daemon.on("GET /pipelines/x", late.answer);
    const second = store().openPipeline("x");
    await first;
    rename("a", "Drafter");
    late.release();
    await second;
    expect([tabs(), nodeNames(tab("x").pipeline), past(), store().pendingSingleTab]).toEqual(["[x*]", "Start Drafter End", { x: 1 }, null]);
  });
});

describe("one tab at a time (#342)", () => {
  it("replaces the tab in front, and asks first when it holds unsaved work", async () => {
    await openAll("x");
    store().setSingleTabMode(true);
    expect({ ...localStorage }).toEqual({ "pdo.ui.tabsDisabled": "true" });
    await openAll("y");
    await store().openRunPipeline("r1");
    expect([tabs(), store().pendingSingleTab]).toEqual(["[__run__r1]", null]);
    await openAll("x");
    rename("a", "Drafter");
    await openAll("y");
    expect([tabs(), store().pendingSingleTab?.tab?.id, past()]).toEqual(["[x*]", "y", { x: 1 }]);
    store().cancelPendingSingleTab();
    store().confirmPendingSingleTab();
    expect([tabs(), store().pendingSingleTab]).toEqual(["[x*]", null]);
    await openAll("y");
    store().confirmPendingSingleTab();
    expect([tabs(), store().pendingSingleTab, past()]).toEqual(["[y]", null, {}]);
    // Changed on disk a moment ago is no unsaved work.
    await store().reloadPipeline("y");
    expect(tab("y").externalDirty).toBe(true);
    await openAll("z");
    expect(tabs()).toBe("[z]");
    store().setSingleTabMode(false);
    await openAll("x");
    expect([tabs(), { ...localStorage }]).toEqual(["z [x]", { "pdo.ui.tabsDisabled": "false" }]);
  });

  it("closes the others when it is turned on, and asks first when one holds unsaved work", async () => {
    await openAll("x", "y", "z");
    store().setActiveTab("y");
    store().setSelection({ kind: "node", id: "b" });
    store().setSingleTabMode(true);
    expect([tabs(), store().pendingSingleTab]).toEqual(["[y] | node b", null]);
    store().setSingleTabMode(false);
    await openAll("x");
    rename("a", "Drafter");
    store().setActiveTab("y");
    store().setSingleTabMode(true);
    expect([tabs(), store().pendingSingleTab?.tab, store().pendingSingleTab?.victims.map((t) => t.id)]).toEqual(["[y] x* | node b", null, ["x"]]);
    store().confirmPendingSingleTab();
    expect([tabs(), store().pendingSingleTab, past()]).toEqual(["[y] | node b", null, {}]);
    // A tab with unsaved work in front is the one that stays: nothing to ask.
    store().setSingleTabMode(false);
    rename("b", "Critic");
    store().setSingleTabMode(true);
    expect([tabs(), store().pendingSingleTab]).toEqual(["[y*] | node b", null]);
    // One of several is enough to ask.
    store().setSingleTabMode(false);
    await openAll("x", "z");
    store().setSingleTabMode(true);
    expect([tabs(), store().pendingSingleTab?.victims.map((t) => t.id)]).toEqual(["y* x [z]", ["y", "x"]]);
  });
});

describe("closing and moving", () => {
  it("brings the last tab forward with what was selected in it, and forgets the rest", async () => {
    await openAll("x", "y", "z");
    rename("c", "Closer");
    store().setSelection({ kind: "node", id: "c" });
    store().setActiveTab("x");
    rename("a", "Drafter");
    // Undo is for the tab in front only.
    store().undo();
    expect([tab("x"), tab("z")].map((t) => nodeNames(t.pipeline))).toEqual(["Start A End", "Start Closer End"]);
    store().redo();
    const said: string[] = [];
    const after = (gesture: () => void) => {
      gesture();
      said.push(`${tabs()} ${JSON.stringify(past())}`);
    };
    after(() => store().closeTab("x"));
    after(() => store().closeTab("z"));
    after(() => store().closeTab("y"));
    after(() => store().closeTab("y"));
    await openAll("z");
    said.push(tabs());
    expect(said).toEqual([`y [z*] | node c {"z":1}`, "[y] {}", " {}", " {}", "[z]"]);
  });

  it("closes several at once: the tab in front stays there unless it is one of them", async () => {
    const said: Record<string, string> = {};
    for (const ids of [[], ["y"], ["x", "y"], ["z"], ["z", "y"], ["x", "y", "z"], ["nowhere"]]) {
      useEditStore.setState(CLEAN);
      await openAll("x", "y", "z");
      for (const [id, picked] of [["x", "a"], ["y", "b"], ["z", "c"]]) {
        store().setActiveTab(id);
        store().setSelection({ kind: "node", id: picked });
      }
      rename("c", "Closer");
      const { selection } = store();
      store().closeTabs(ids);
      said[ids.join(" ")] = `${tabs()} ${JSON.stringify(past())}`;
      if (!ids.includes("z")) expect(store().selection).toBe(selection);
    }
    expect(said).toEqual({ "": `x y [z*] | node c {"z":1}`, y: `x [z*] | node c {"z":1}`, "x y": `[z*] | node c {"z":1}`, z: "x [y] | node b {}", "z y": "[x] | node a {}", "x y z": " {}", nowhere: `x y [z*] | node c {"z":1}` });
  });

  it("moves a tab along the bar, the one in front stays in front", async () => {
    await openAll("x", "y", "z");
    const said = [["z", 0], ["z", 2], ["x", 1], ["nowhere", 0]].map(([id, to]) => {
      store().moveTab(id as string, to as number);
      return tabs();
    });
    expect(said).toEqual(["[z] x y", "x y [z]", "y x [z]", "y x [z]"]);
  });

  it("takes back what was done in the tab in front, not in another", async () => {
    await openAll("x", "y");
    rename("b", "Critic");
    store().undo();
    expect([nodeNames(tab("x").pipeline), nodeNames(tab("y").pipeline), past()]).toEqual(["Start A End", "Start B End", { y: 0 }]);
    // Redone, it can be undone again.
    store().redo();
    expect([nodeNames(tab("y").pipeline), past()]).toEqual(["Start Critic End", { y: 1 }]);
  });

  it("keeps what is selected in each tab, while it is still there", async () => {
    const pipeline = flow([node("a"), node("b")], ["a.out>b.in", "b.out>a.in"], {
      name: "x", loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }], notes: [{ id: "n1", content: "hi", view: { x: 0, y: 0 } }] as never,
    });
    daemon.pipelines.set("x", { pipeline, prompts: {} });
    // What was picked is gone, others of its kind stay.
    const gone = { nodes: [node("z")], edges: [wire("z.out>z.in")], loops: [{ id: "other", kind: "bounded", members: ["z"], max_iter: 1 }] as never, notes: [{ id: "n2", content: "", view: null }] as never };
    const said: Record<string, string[]> = {};
    const picks: Selection[] = [{ kind: "node", id: "a" }, { kind: "edge", id: null, edgeIndex: 1 }, { kind: "region", id: null, regionId: "review" }, { kind: "note", id: null, noteId: "n1" }, { kind: "run", id: null }];
    for (const pick of picks) {
      useEditStore.setState(CLEAN);
      await openAll("x", "y");
      store().setActiveTab("x");
      store().setSelection(pick);
      store().setActiveTab("x");
      const seen = [tabs()];
      store().setActiveTab("y");
      seen.push(tabs());
      store().setActiveTab("x");
      seen.push(tabs());
      store().leaveTabs();
      store().leaveTabs();
      seen.push(tabs());
      store().setActiveTab("x");
      seen.push(tabs());
      store().setActiveTab("y");
      useEditStore.setState((s) => ({ openTabs: s.openTabs.map((t) => (t.id === "x" ? { ...t, pipeline: { ...t.pipeline, ...gone } } : t)) }));
      store().setActiveTab("x");
      said[pick.kind] = [...seen, tabs()];
    }
    expect(said).toEqual({ node: ["[x] y | node a", "x [y]", "[x] y | node a", "x y", "[x] y | node a", "[x] y"], edge: ["[x] y | edge 1", "x [y]", "[x] y | edge 1", "x y", "[x] y | edge 1", "[x] y"], region: ["[x] y | region review", "x [y]", "[x] y | region review", "x y", "[x] y | region review", "[x] y"], note: ["[x] y | note n1", "x [y]", "[x] y | note n1", "x y", "[x] y | note n1", "[x] y"], run: ["[x] y | run", "x [y]", "[x] y", "x y", "[x] y", "[x] y"] });
    // The Run's own panel comes back on a Run's tab.
    await store().openRunPipeline("r1");
    store().setSelection({ kind: "run", id: null });
    store().setActiveTab("y");
    store().closeTab("y");
    expect(tabs()).toBe("x [__run__r1] | run");
  });
});

describe("saving", () => {
  it("writes the file as the tab shows it, when asked and not before", async () => {
    const legacy = (max_iter: unknown) => ({ ...node("l"), type: "loop", max_iter }) as never;
    const pipeline = flow([start(), node("a"), legacy(4), legacy("$laps")], ["start.prompt>a.prompt"], { name: "x", variables: { laps: { type: "int", default: 3 } } });
    daemon.pipelines.set("x", { pipeline, prompts: { a: "Read." } });
    await openAll("x");
    store().updateNode("a", { model: "opus", effort: "high" });
    store().addNote({ id: "n1", content: "Two\nlines", view: { x: 1, y: 2 } } as never);
    store().updatePrompt("a", "Read it all.");
    await wait(60_000);
    expect([tabs(), daemon.sent()]).toEqual(["[x*]", []]);
    const shown = tab("x").pipeline;
    expect(await store().save("x")).toEqual({ ok: true, id: "x", renamed: false });
    const written = daemon.pipelines.get("x")!;
    expect([docLines(written.pipeline).slice(3), written.prompts]).toEqual([
      [
        "start start Start @0,0 out prompt",
        `a agent A @0,0 out out {"harnesses":{"claude":{"effort":"high","model":"opus"}},"isolated_worktree":false}`,
        `l loop L @0,0 out out {"max_iter":4}`,
        `l loop L @0,0 out out {"max_iter":"$laps"}`,
        "start.prompt>a.prompt",
        "note n1 @1,2 \"Two\\nlines\"",
      ],
      { a: "Read it all." },
    ]);
    store().closeTab("x");
    await openAll("x");
    // Read again, it is what was shown; the file only spells out the harness and where a node works.
    const again = tab("x").pipeline.nodes.map((n) => ({ ...n, harnesses: undefined, isolated_worktree: undefined }));
    expect(changes(shown, { ...tab("x").pipeline, nodes: again })).toEqual([]);
    expect([tabs(), past(), store().lastSavedAt]).toEqual(["[x]", {}, { x: 1798020060000 }]);
    // A key taken back is no longer in the file.
    store().updateNode("a", { effort: null, model: null });
    await store().save("x");
    expect(docLines(daemon.pipelines.get("x")!.pipeline)).toEqual([
      `name: "x"`,
      `version: "1.0"`,
      `variables: {"laps":{"default":3,"type":"int"}}`,
      "start start Start @0,0 out prompt",
      `a agent A @0,0 out out {"isolated_worktree":false}`,
      `l loop L @0,0 out out {"max_iter":4}`,
      `l loop L @0,0 out out {"max_iter":"$laps"}`,
      "start.prompt>a.prompt",
      "note n1 @1,2 \"Two\\nlines\"",
    ]);
  });

  it("says why the daemon refused, with the line, and keeps the work", async () => {
    await openAll("x");
    rename("a", "Drafter");
    daemon.on("PUT /pipelines/x", new Refusal(422, { message: "bad indentation", line: 7 }));
    expect(await store().save("x")).toBeUndefined();
    expect([tabs(), tab("x").saveError, store().lastSavedAt]).toEqual(["[x*]", { message: "bad indentation", line: 7 }, {}]);
    // Its work is only here: another pipeline does not take its place without a question.
    store().setSingleTabMode(true);
    await openAll("y");
    expect([tabs(), store().pendingSingleTab?.tab?.id]).toEqual(["[x*]", "y"]);
    store().cancelPendingSingleTab();
    store().setSingleTabMode(false);
    store().clearSaveError("x");
    expect(tab("x").saveError).toBeUndefined();
    await store().save("x");
    daemon.on("PUT /pipelines/x", undefined);
    await store().save("x");
    expect([tabs(), tab("x").saveError, nodeNames(daemon.pipelines.get("x")!.pipeline)]).toEqual(["[x]", undefined, "Start Drafter End"]);
    expect([await store().save("nowhere"), await store().openPipelineVersion("x", 1), await store().save("__version__x@1")]).toEqual([undefined, undefined, undefined]);
  });

  it("reads again what the daemon says of the file, in a pipeline's tab and in a Run's (CORE-88, CORE-241)", async () => {
    daemon.options.lint = (p) => (p.edges.length < 2 ? ["Start leads nowhere"] : []);
    await openAll("x");
    await store().openRunPipeline("r1");
    store().startRunEditing("__run__r1");
    const said = () => ["x", "__run__r1"].map((id) => tab(id).diagnostics);
    const seen = [said()];
    for (const id of ["x", "__run__r1"]) {
      store().setActiveTab(id);
      store().deleteEdge(0);
      await store().save(id);
      seen.push(said());
    }
    // What it said stays when it cannot be read again: the save stands.
    store().setActiveTab("x");
    store().addEdge(wire("start.prompt>a.prompt"));
    daemon.on("GET /pipelines/x", refuse("busy", 500));
    await store().save("x");
    seen.push(said());
    expect(seen).toEqual([[[], []], [["Start leads nowhere"], []], [["Start leads nowhere"], ["Start leads nowhere"]], [["Start leads nowhere"], ["Start leads nowhere"]]]);
    expect(tabs()).toBe("[x] __run__r1");
  });

  it("follows the file when its name moved it, with the work and its Undo (#774)", async () => {
    await openAll("x", "y");
    store().setActiveTab("x");
    rename("a", "Drafter");
    store().updatePipelineMeta({ name: "Ship it" });
    store().setSelection({ kind: "node", id: "a" });
    await store().save("x");
    const seen = () => [tabs(), past(), store().lastSavedAt, store().lastRekey, nodeNames(store().openTabs[0].pipeline)];
    expect(seen()).toEqual(["[ship-it] y | node a", { "ship-it": 2 }, { "ship-it": 1798020000000 }, { from: "x", to: "ship-it" }, "Start Drafter End"]);
    // From the list: the tab behind follows, with its own selection.
    rename("a", "Writer");
    store().setSelection({ kind: "node", id: "a" });
    store().setActiveTab("y");
    await store().renamePipeline("ship-it", "Deliver");
    expect([seen(), store().openTabs[0].pipeline.name, store().pipelines.map((p) => p.id)]).toEqual([
      ["deliver* [y]", { deliver: 3 }, { deliver: 1798020000000 }, { from: "ship-it", to: "deliver" }, "Start Writer End"],
      "Deliver",
      ["deliver", "y", "z"],
    ]);
    store().setActiveTab("deliver");
    expect(tabs()).toBe("[deliver*] y | node a");
    // The same file: nothing moves. Not open: only the list.
    const { openTabs } = store();
    await store().renamePipeline("y", "Y");
    await store().renamePipeline("z", "Zed");
    expect([store().openTabs === openTabs, store().pipelines.map((p) => `${p.id} ${p.name}`)]).toEqual([true, ["deliver Deliver", "y Y", "zed Zed"]]);
    await expect(store().renamePipeline("y", "Zed")).rejects.toThrow("a pipeline is already named 'zed'");
    expect(tabs()).toBe("[deliver*] y | node a");
  });
});

describe("a pipeline changed or removed elsewhere", () => {
  it("shows the new file for two seconds as changed, unless the tab holds unsaved work", async () => {
    await openAll("x");
    rename("a", "Drafter");
    await store().save("x");
    daemon.pipelines.get("x")!.pipeline = one("n", { name: "x" });
    await store().reloadPipeline("x");
    const seen = () => [nodeNames(tab("x").pipeline), tabs(), tab("x").externalDirty, past()];
    expect(seen()).toEqual(["Start N End", "[x]", true, { x: 0 }]);
    // Nothing to take back, nor to do again.
    store().undo();
    store().redo();
    expect(seen()).toEqual(["Start N End", "[x]", true, { x: 0 }]);
    await wait(1_999);
    expect(tab("x").externalDirty).toBe(true);
    await wait(1);
    expect(tab("x").externalDirty).toBe(false);
    rename("n", "Mine");
    daemon.pipelines.get("x")!.pipeline = one("m", { name: "x" });
    daemon.sent(/./);
    await store().reloadPipeline("x");
    await store().reloadPipeline("y");
    expect([seen(), daemon.sent(/./)]).toEqual([["Start Mine End", "[x*]", false, { x: 1 }], []]);
    // Each tab for itself: the file of the second one comes in beside the work of the first.
    await openAll("y");
    daemon.pipelines.get("y")!.pipeline = one("k", { name: "y" });
    await store().reloadPipeline("y");
    expect(["x", "y"].map((id) => nodeNames(tab(id).pipeline))).toEqual(["Start Mine End", "Start K End"]);
  });

  it("leaves the list and the bar once deleted", async () => {
    await store().loadPipelines();
    await openAll("x", "y", "z");
    rename("c", "Closer");
    store().setSelection({ kind: "node", id: "c" });
    await store().removePipeline("y");
    const seen = [tabs()];
    await store().removePipeline("z");
    seen.push(tabs(), store().pipelines.map((p) => p.id).join(" "), JSON.stringify(past()));
    expect(seen).toEqual(["x [z*] | node c", "[x]", "x", "{}"]);
    for (const [refusal, why] of [[new Refusal(409, { error: "Cannot delete: 1 active run(s)" }), "Cannot delete: 1 active run(s)"], [refuse("the disk is full", 500), "the disk is full"], [new Refusal(500, null), "DELETE /pipelines/x failed: 500"]] as const) {
      daemon.on("DELETE /pipelines/x", refusal);
      await expect(store().removePipeline("x")).rejects.toThrow(why);
    }
    expect([tabs(), store().pipelines.map((p) => p.id)]).toEqual(["[x]", ["x"]]);
  });

  it("takes the copy of the library over its own, in both kinds of tab", async () => {
    const yaml = (id: string, name = "x") => `name: ${name}\nversion: "2"\nnodes:\n  - id: ${id}\n    name: ${id.toUpperCase()}\n    type: agent\nedges: []\n`;
    await openAll("x");
    rename("a", "Drafter");
    await store().reloadFromLibrary("x", yaml("k"));
    await store().openRunPipeline("r1");
    store().startRunEditing("__run__r1");
    rename("a", "Drafter");
    await store().reloadFromLibrary("__run__r1", yaml("q"));
    const seen = () => store().openTabs.map((t) => [t.id, nodeNames(t.pipeline), t.dirty, past()[t.id], store().lastSavedAt[t.id] != null, t.saveError?.message]);
    expect(seen()).toEqual([["x", "K", false, 0, true, undefined], ["__run__r1", "Q", false, 0, true, undefined]]);
    await store().reloadFromLibrary("x", yaml("w", "moved"));
    expect(seen()).toEqual([["moved", "W", false, 0, true, undefined], ["__run__r1", "Q", false, 0, true, undefined]]);
    daemon.on("PUT /pipelines/moved", refuse("does not read", 422));
    await store().reloadFromLibrary("moved", yaml("v"));
    await store().reloadFromLibrary("nowhere", yaml("v"));
    expect(seen()).toEqual([["moved", "W", false, 0, true, "does not read"], ["__run__r1", "Q", false, 0, true, undefined]]);
  });
});

describe("a Run's own pipeline (ADR-0085)", () => {
  const RUN = "__run__r1";
  const follow = async (over: Partial<EditorPipelineDef> = {}, run = {}) => {
    daemon.runs.set("r1", { pipeline: { ...one("a", { name: "x" }), ...over }, prompts: {}, run });
    await store().openRunPipeline("r1");
  };
  const LOCKED = () => [tabs(), tab(RUN).runEditing ?? false, nodeNames(tab(RUN).pipeline)];

  it("changes only once « Edit for this run » is on, and only that Run", async () => {
    await follow();
    rename("a", "Drafter");
    expect(LOCKED()).toEqual([`[${RUN}]`, false, "Start A End"]);
    await openAll("x");
    store().startRunEditing("x");
    expect(tab("x").runEditing).toBeUndefined();
    store().setActiveTab(RUN);
    store().startRunEditing(RUN);
    rename("a", "Drafter");
    daemon.sent();
    expect(await store().save(RUN)).toEqual({ ok: true, id: RUN });
    expect([LOCKED(), calls(), nodeNames(daemon.pipelines.get("x")!.pipeline)]).toEqual([["[__run__r1] x", true, "Start Drafter End"], ["PUT /runs/r1/pipeline"], "Start A End"]);
  });

  it("goes back to what the Run plays when the editing ends without a save", async () => {
    await follow();
    store().startRunEditing(RUN);
    rename("a", "Saved");
    store().updatePrompt("a", "Saved.");
    await store().save(RUN);
    await store().finishRunEditing(RUN);
    expect([LOCKED(), past(), tab(RUN).prompts]).toEqual([[`[${RUN}]`, false, "Start Saved End"], { [RUN]: 0 }, { a: "Saved." }]);
    store().startRunEditing(RUN);
    rename("a", "Lost");
    store().updatePrompt("a", "Lost.");
    store().setSelection({ kind: "node", id: "a" });
    await store().finishRunEditing(RUN);
    expect([LOCKED(), past(), tab(RUN).prompts]).toEqual([[`[${RUN}]`, false, "Start Saved End"], { [RUN]: 0 }, { a: "Saved." }]);
    // The Run was archived meanwhile: locked all the same.
    store().startRunEditing(RUN);
    rename("a", "Kept");
    daemon.on("GET /runs/r1/pipeline", refuse("archived", 404));
    await store().finishRunEditing(RUN);
    expect(LOCKED()).toEqual([`[${RUN}]`, false, "Start Kept End"]);
    await store().finishRunEditing("nowhere");
  });

  it("follows the reader's grid again without a word left in the file", async () => {
    await follow();
    store().startRunEditing(RUN);
    store().updatePipelineMeta({ grid_size: "L" });
    expect(tab(RUN).pipeline.grid_size).toBe("L");
    store().updatePipelineMeta({ grid_size: null });
    expect("grid_size" in tab(RUN).pipeline).toBe(false);
  });

  it("closes its tab when the Run was archived under it, and says any other refusal", async () => {
    await openAll("x");
    await follow();
    store().startRunEditing(RUN);
    rename("a", "Drafter");
    store().setSelection({ kind: "node", id: "a" });
    daemon.on("PUT /runs/r1/pipeline", refuse("the disk is full", 500));
    await store().save(RUN);
    expect([tabs(), tab(RUN).saveError]).toEqual([`x [${RUN}*] | node a`, { message: "the disk is full", line: undefined }]);
    daemon.on("PUT /runs/r1/pipeline", refuse("no such run", 404));
    expect(await store().save(RUN)).toBeUndefined();
    expect([tabs(), past(), store().lastSavedAt]).toEqual(["[x]", {}, {}]);
    await store().openRunPipeline("r2");
    await openAll("x");
    store().startRunEditing("__run__r2");
    daemon.on("PUT /runs/r2/pipeline", refuse("no such run", 404));
    await store().save("__run__r2");
    expect(tabs()).toBe("[x]");
    // The last tab of all: the page is left with none.
    await store().openRunPipeline("r2");
    store().startRunEditing("__run__r2");
    store().closeTab("x");
    await store().save("__run__r2");
    expect(tabs()).toBe("");
  });

  it("becomes the pipeline everyone starts from, saved for the Run first", async () => {
    await openAll("x");
    await follow({}, { pipeline_id: "x" });
    store().startRunEditing(RUN);
    rename("a", "Drafter");
    daemon.on("PUT /runs/r1/pipeline", refuse("the disk is full", 500));
    await expect(store().overwriteDefaultPipeline(RUN)).rejects.toThrow("the disk is full");
    expect(nodeNames(daemon.pipelines.get("x")!.pipeline)).toBe("Start A End");
    daemon.on("PUT /runs/r1/pipeline", undefined);
    daemon.sent();
    await store().overwriteDefaultPipeline(RUN);
    expect(calls()).toEqual(["PUT /runs/r1/pipeline", "POST /runs/r1/pipeline/overwrite-default"]);
    expect([tabs(), nodeNames(tab("x").pipeline), nodeNames(daemon.pipelines.get("x")!.pipeline), store().pipelines.length]).toEqual([`x [${RUN}]`, "Start Drafter End", "Start Drafter End", 3]);
    await store().overwriteDefaultPipeline(RUN);
    expect(calls()).toEqual(["POST /runs/r1/pipeline/overwrite-default"]);
    await store().overwriteDefaultPipeline("x");
    expect(daemon.sent()).toEqual([]);
  });

  describe("the cost cap of its loops (CORE-218)", () => {
    const loop = (id: string, max_cost_usd?: unknown) => ({ id, kind: "bounded", members: ["a"], max_iter: 3, max_cost_usd });
    const caps = () => (tab(RUN).pipeline.loops ?? []).map((l) => `${l.id} ${l.max_cost_usd ?? "none"}`).join(", ");
    const sent = () => daemon.sent(/commands/).map((l) => l.slice(l.indexOf("{")));
    const cap = (id: string, max_cost_usd: unknown) => store().updateRegion(id, { max_cost_usd } as never);
    const edit = async (loops: unknown[], run: Record<string, unknown> = {}, over: Partial<EditorPipelineDef> = {}) => {
      await follow({ loops: loops as never, ...over }, run);
      store().startRunEditing(RUN, run);
      daemon.sent(/./);
    };

    it("starts from what the Run applies, and a save sends only the caps that were changed", async () => {
      await edit([loop("l1", 5), loop("l2", 5), loop("l3", 5), loop("l4"), loop("l5", "$budget"), loop("l6", 5), { id: "c1", kind: "collection", members: ["a"], over: "x" }], { region_max_cost_overrides: { l1: 9, l2: null, c1: 4 } }, { variables: { budget: { type: "float", default: 2.5 } } });
      expect([caps(), tab(RUN).dirty]).toEqual(["l1 9, l2 none, l3 5, l4 none, l5 $budget, l6 5, c1 none", false]);
      await store().save(RUN);
      expect(sent()).toEqual([]);
      cap("l1", 12);
      cap("l3", null);
      cap("l4", 0.5);
      await store().save(RUN);
      expect([sent(), daemon.runs.get("r1")!.run.region_max_cost_overrides]).toEqual([
        [
          `{"kind":"set_region_max_cost","region_id":"l1","max_cost_usd":12}`,
          `{"kind":"set_region_max_cost","region_id":"l3","max_cost_usd":null}`,
          `{"kind":"set_region_max_cost","region_id":"l4","max_cost_usd":0.5}`,
        ],
        { l1: 12, l2: null, c1: 4, l3: null, l4: 0.5 },
      ]);
      // An expression goes by the file alone; a number in its place by the command.
      cap("l6", "$budget");
      cap("l5", 7);
      await store().save(RUN);
      expect([sent(), caps(), tab(RUN).saveError]).toEqual([[`{"kind":"set_region_max_cost","region_id":"l5","max_cost_usd":7}`], "l1 12, l2 none, l3 none, l4 0.5, l5 7, l6 $budget, c1 none", undefined]);
      await store().save(RUN);
      expect(sent()).toEqual([]);
    });

    it("says which cap the Run refused, and sends it again with the next save", async () => {
      await edit([loop("l1", 5), loop("l2", 5)], { region_max_cost_overrides: { l1: 8 } });
      cap("l1", 1);
      cap("l2", 20);
      daemon.on("POST /runs/r1/commands", ({ body }: { body: never }) => ((body as { region_id: string }).region_id === "l1" ? refuse("below what it spent", 400) : null));
      await store().save(RUN);
      expect([sent().length, tab(RUN).saveError, tab(RUN).dirty, daemon.runs.get("r1")!.pipeline.loops!.map((l) => l.max_cost_usd)]).toEqual([2, { message: "Saved, but the cost cap of 'l1' was not applied to the run: below what it spent" }, false, [1, 20]]);
      daemon.on("POST /runs/r1/commands", undefined);
      await store().save(RUN);
      expect([sent(), tab(RUN).saveError]).toEqual([[`{"kind":"set_region_max_cost","region_id":"l1","max_cost_usd":1}`], undefined]);
      // Both are the Run's now: put back from elsewhere to what they were, they follow.
      store().followRunCostCaps(RUN, { l1: 8, l2: 5 });
      expect(caps()).toBe("l1 8, l2 5");
    });

    it("follows the Run again once a refused cap is taken back", async () => {
      await edit([loop("l1", 5)], { region_max_cost_overrides: { l1: 8 } });
      cap("l1", 1);
      daemon.on("POST /runs/r1/commands", refuse("below what it spent", 400));
      await store().save(RUN);
      store().followRunCostCaps(RUN, { l1: 7 });
      expect(caps()).toBe("l1 1");
      cap("l1", 8);
      store().followRunCostCaps(RUN, { l1: 9 });
      expect(caps()).toBe("l1 9");
    });

    it("leaves alone a loop drawn here whose cap was refused, when that cap is given elsewhere", async () => {
      await edit([]);
      store().addEdge(wire("a.out>a.prompt"));
      const drawn = tab(RUN).pipeline.loops![0].id;
      cap(drawn, 3);
      daemon.on("POST /runs/r1/commands", refuse("no such loop", 404));
      await store().save(RUN);
      store().followRunCostCaps(RUN, { [drawn]: 4 });
      expect(caps()).toBe(`${drawn} 3`);
    });

    it("saves the file and says so when the Run's caps cannot be read", async () => {
      await edit([loop("l1", 5)]);
      cap("l1", 8);
      daemon.on("GET /runs/r1", refuse("the daemon is busy", 500));
      await store().save(RUN);
      expect([sent(), tab(RUN).saveError, daemon.runs.get("r1")!.pipeline.loops![0].max_cost_usd]).toEqual([[], { message: "Saved, but the run's cost caps could not be read, so a changed cap was not applied to it: the daemon is busy" }, 8]);
    });

    it("reads nothing more of a Run without a loop that turns", async () => {
      await edit([{ id: "c1", kind: "collection", members: ["a"], over: "x" }]);
      rename("a", "Drafter");
      await store().save(RUN);
      expect(calls(/./)).toEqual(["PUT /runs/r1/pipeline", "GET /runs/r1/pipeline"]);
    });

    it("follows a cap changed elsewhere while it is untouched, in the history too", async () => {
      await edit([loop("l1", 5), loop("l2", 5)]);
      rename("a", "Drafter");
      cap("l2", 6);
      await openAll("x");
      store().setActiveTab(RUN);
      store().followRunCostCaps(RUN, { l1: 8, l2: 9, elsewhere: 1 });
      const seen = [caps()];
      expect(nodeNames(tab("x").pipeline)).toBe("Start A End");
      const { openTabs } = store();
      store().followRunCostCaps(RUN, { l1: 8, l2: 9 });
      store().followRunCostCaps(RUN, null);
      expect(store().openTabs).toBe(openTabs);
      store().undo();
      seen.push(caps());
      store().undo();
      seen.push(caps());
      store().redo();
      store().redo();
      seen.push(caps());
      expect(store().history[RUN].future).toEqual([]);
      expect(seen).toEqual(["l1 8, l2 6", "l1 8, l2 9", "l1 8, l2 9", "l1 8, l2 6"]);
      daemon.runs.get("r1")!.run.region_max_cost_overrides = { l1: 8, l2: 9 };
      await store().save(RUN);
      expect(sent()).toEqual([`{"kind":"set_region_max_cost","region_id":"l2","max_cost_usd":6}`]);
      // What a save sent is now the Run's: a change elsewhere is followed again.
      store().followRunCostCaps(RUN, { l1: 8, l2: 3 });
      expect(caps()).toBe("l1 8, l2 3");
    });

    it("never puts back a cap changed elsewhere that the tab has not heard of", async () => {
      await edit([loop("l1", 5)]);
      daemon.runs.get("r1")!.run.region_max_cost_overrides = { l1: 8 };
      rename("a", "Drafter");
      await store().save(RUN);
      expect(sent()).toEqual([]);
    });

    it("keeps what it followed while a save was on its way", async () => {
      await edit([loop("l1", 5), loop("l2", 5)]);
      cap("l2", 6);
      const slow = holding(null);
      daemon.on("PUT /runs/r1/pipeline", slow.answer);
      const saving = store().save(RUN);
      await wait();
      store().followRunCostCaps(RUN, { l1: 8 });
      slow.release();
      await saving;
      expect(caps()).toBe("l1 8, l2 6");
      store().followRunCostCaps(RUN, { l1: 4, l2: 6 });
      expect(caps()).toBe("l1 4, l2 6");
    });

    it("follows nothing while the Run is only watched, nor once the editing is over", async () => {
      await follow({ loops: [loop("l1", 5)] as never });
      store().followRunCostCaps(RUN, { l1: 8 });
      store().startRunEditing(RUN);
      await store().finishRunEditing(RUN);
      store().followRunCostCaps(RUN, { l1: 8 });
      store().followRunCostCaps("nowhere", { l1: 8 });
      expect([caps(), tab(RUN).runCostCaps]).toEqual(["l1 5", undefined]);
    });
  });
});

describe("versions (ADR-0088)", () => {
  it("« Save » writes at once in a tab without a shared draft, and never a version", async () => {
    await openAll("x");
    rename("a", "Drafter");
    await store().requestSave("x");
    expect([tabs(), store().saveVersionFor]).toEqual(["[x]", null]);
    await store().openPipelineVersion("x", 1);
    daemon.sent();
    expect([store().requestSave("__version__x@1"), store().requestSave("nowhere"), daemon.sent()]).toEqual([undefined, undefined, []]);
  });
});
