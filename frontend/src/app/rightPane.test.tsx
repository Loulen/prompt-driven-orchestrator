import { act, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { flow, node, start, end } from "../test/pipelineDoc";
import { clock, runOf, step } from "../test/runs";
import { closeShell, daemon, follow, openShell, trigger, type World } from "../test/shell";
import { click, control, look, press, settle } from "../test/steps";
import { held, refuse } from "../test/workspaceDaemon";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The pane on the right: which panel it gives to what is selected, in a pipeline and on a Run. */
afterEach(closeShell);

const ship = flow([start(), node("a"), node("b"), end()], ["start.prompt>a.in", "a.out>b.in", "b.out>end.result"], {
  name: "ship",
  loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }] as never,
  notes: [{ id: "n1", content: "a note", view: { x: 0, y: 0 } }] as never,
});
const defs = [{ id: "a", name: "Writer", node_type: "agent" }, { id: "b", name: "Reader", node_type: "agent" }] as never;
const marks = { start_node: { id: "start", input_path: "_input/output.md", started_at: clock("09:45"), target_node_ids: ["a"], input_images: [], input_files: [] }, end_node: { id: "end", ports: [{ name: "result", reason: null, reached: false }] } } as never;
const run = (id: string, a: string, b: string | null, over: object = {}) => ({ run: runOf({ a: step(a as never), ...(b ? { b: step(b as never) } : {}) }, { run_id: id, name: `Run ${id}`, pipeline_name: "ship", pipeline_id: "ship", node_defs: defs, ...(marks as object), ...over }), pipeline: { ...ship, nodes: [...ship.nodes, node("c")] } });
const WORLD: World = { pipelines: { ship }, runs: { r1: run("r1", "completed", null), r2: run("r2", "completed", "awaiting_user") }, triggers: [trigger("nightly", "ship", { project_id: "p2" } as never)], projects: [{ id: "p1", name: "Bank", members: [] }, { id: "p2", name: "Shop", members: [] }] as never };
/** The pane of the right, its first lines. */
const pane = () => {
  const box = document.querySelector<HTMLElement>("[data-panel][data-testid=right], [data-panel]#right");
  return box ? look(box)!.filter((l) => !/Zoom|Expand|Collapse/.test(l)).slice(0, 3).map((l) => l.slice(0, 160)) : null;
};
const pick = async (selection: object) => {
  act(() => useEditStore.getState().setSelection(selection as never));
  await settle(300);
};
const THINGS = {
  nothing: { kind: "none", id: null },
  start: { kind: "node", id: "start" },
  "a node": { kind: "node", id: "a" },
  "a node not begun": { kind: "node", id: "b" },
  end: { kind: "node", id: "end" },
  "a wire": { kind: "edge", id: null, edgeIndex: 1 },
  "a loop": { kind: "region", id: null, regionId: "review" },
  "a note": { kind: "note", id: null, noteId: "n1" },
  "a node added to the Run alone": { kind: "node", id: "c" },
  "a node that is gone": { kind: "node", id: "zed" },
};

it("gives each thing selected its own panel, in a pipeline then on a Run", async () => {
  const seen: unknown[] = [];
  for (const address of ["#/pipelines/instance/ship", "#/runs/r1"]) {
    await openShell(address, WORLD);
    seen.push(document.getElementById("right")!.dataset.collapsed === "true" ? "folded" : "open");
    for (const [what, selection] of Object.entries(THINGS)) {
      await pick(selection);
      seen.push([what, pane(), document.querySelector<HTMLElement>("[data-testid=inspector-locked]")?.dataset.locked ?? "-"]);
    }
    seen.push(address);
    await closeShell();
  }
  expect(seen).toEqual([
    "folded",
    ["nothing", [], "-"],
    [
      "start",
      [
        "<play> Pipeline start start‹Every run begins here: the prompt enters the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see its",
        "[<chevron-down> Outputs 1]",
        "<file-text> prompt",
      ],
      "-",
    ],
    ["a node", ["<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›", "[<chevron-down> Node]", "Id‹Id›"], "-"],
    ["a node not begun", ["<bot: Agent> B‹B› b [<star> Save to library]‹Save to library›", "[<chevron-down> Node]", "Id‹Id›"], "-"],
    [
      "end",
      [
        "<square> Pipeline end end‹Every run ends here: the result leaves the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see why it ",
        "[<chevron-down> Inputs 1]",
        "<file-text> result",
      ],
      "-",
    ],
    ["a wire", ["<arrow-right> A‹A› .out <arrow-right> B‹B›", "A.out → B.in‹A.out → B.in›", "[<chevron-down> Outputs 1]"], "false"],
    ["a loop", ["<repeat> review‹review› loop", "review · max 3", "[<chevron-down> Bound]"], "false"],
    ["a note", ["<sticky-note> Note n1‹Canvas note: never runs, no port, not in the diff›", "{Note: a note}"], "false"],
    ["a node added to the Run alone", [], "-"],
    ["a node that is gone", [], "-"],
    "#/pipelines/instance/ship",
    "open",
    [
      "nothing",
      [
        "[on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
        "[<x> Close pipeline info]",
        "<loader-circle: Running> ship‹ship› r1‹r1›",
      ],
      "-",
    ],
    [
      "start",
      ["<play> Run start start runtime‹Filled in by the runtime› [<external-link> View as markdown]", "[<chevron-down> Input]", "Loading input…"],
      "-",
    ],
    ["a node", ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "[<rotate-ccw> Retry] [off <square> Stop]", "<circle-check: Completed> Completed"], "-"],
    ["a node not begun", ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "[<play> Start] [off <square> Stop]", "<circle: Pending> Pending"], "-"],
    ["end", ["<square> Run end end runtime‹Filled in by the runtime›", "[<chevron-down> Termination reasons 1]", "<circle>"], "-"],
    ["a wire", ["<arrow-right> A‹A› .out <arrow-right> B‹B›", "A.out → B.in‹A.out → B.in›", "[<chevron-down> Outputs 1]"], "true"],
    ["a loop", ["<repeat> review‹review› loop · lap 1/3", "review · max 3", "[<chevron-down> Loop cost]"], "true"],
    ["a note", ["<sticky-note> Note n1‹Canvas note: never runs, no port, not in the diff›", "{Note: a note}"], "true"],
    ["a node added to the Run alone", ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "<hourglass> Not started yet", "c"], "-"],
    ["a node that is gone", [], "-"],
    "#/runs/r1",
  ]);
});

it("keeps the panel to what is on screen: a wire of a Run, its info, an old Run, the home, a trigger", async () => {
  const seen: unknown[] = [];
  // What a wire carried in a Run, read in its panel.
  await openShell("#/runs/r2", WORLD);
  await pick(THINGS["a wire"]);
  seen.push(look(document.querySelector("#right")!)!.slice(-3));
  // The info asked for on a Run is the Run's; none stays open on the pipeline opened next.
  await click(control("button", "Pipeline info", "edit-toolbar"));
  await settle(300);
  seen.push(["the info of a Run", pane()]);
  await click("info-panel-close");
  await follow("#/pipelines/instance/ship");
  await pick(THINGS.nothing);
  seen.push(["a pipeline after it", pane(), document.getElementById("right")!.dataset.collapsed]);
  await closeShell();
  // A Run of before its two ends were kept: they say what they are, no more.
  const bare = run("r1", "completed", "completed");
  await openShell("#/runs/r1", { ...WORLD, runs: { r1: { ...bare, run: { ...bare.run, start_node: null, end_node: null } as never } } });
  for (const end of ["start", "end"] as const) {
    await pick(THINGS[end]);
    seen.push([`${end}, of an old Run`, pane()]);
  }
  await closeShell();
  await openShell("#/pipelines/instance/ship", WORLD);
  await click(control("button", "Pipeline info", "edit-toolbar"));
  await settle(300);
  seen.push(["its settings", pane()]);
  await click("topbar-home");
  await settle(300);
  seen.push(["the home", pane()]);
  await click("left-tab-triggers");
  await click(document.querySelector('main [title="nightly"]')!);
  await settle(300);
  seen.push(["a trigger", pane(), document.querySelector("#right")!.textContent!.includes("Shop")]);
  expect(seen).toEqual([
    ["[<chevron-down> Runtime]", "Fired‹Fired› fired‹fired›", "Evaluated‹Evaluated› <repeat> 1‹Iteration› · 09:58:00 AM"],
    [
      "the info of a Run",
      [
        "[on <info>Info]‹Info› [<git-compare>Diff]‹Diff› [<folder-git2>Repos]‹Repositories› [<bot>Manager]‹Manager› [<file-code>YAML]‹YAML›",
        "[<x> Close pipeline info]",
        "<loader-circle: Running> ship‹ship› r2‹r2›",
      ],
    ],
    ["a pipeline after it", [], "true"],
    [
      "start, of an old Run",
      [
        "<play> Pipeline start start‹Every run begins here: the prompt enters the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see its",
        "[<chevron-down> Outputs 1]",
        "<file-text> prompt",
      ],
    ],
    [
      "end, of an old Run",
      [
        "<square> Pipeline end end‹Every run ends here: the result leaves the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see why it ",
        "[<chevron-down> Inputs 1]",
        "<file-text> result",
      ],
    ],
    [
      "its settings",
      ["[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›", "[<x> Close pipeline info]", "<file-code> ship‹ship› template"],
    ],
    ["the home", []],
    ["a trigger", ["<circle>‹Never fired›", "nightly‹nightly›", "[<play>Run]‹Run now› [<pencil> Edit trigger]"], true],
  ]);
});

it("tells what a node is in this Run: a script, an orchestrator, one whose changes can be read", async () => {
  const kinds = [{ id: "a", name: "Writer", node_type: "script" }, { id: "b", name: "Reader", node_type: "agent", orchestrator: true }];
  const live = () => step("running", { isolated_worktree: true });
  const seen: unknown[] = [];
  for (const no_repo of [false, true]) {
    const r1 = { run: runOf({ a: live(), b: live() }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: kinds as never, no_repo, ...(marks as object) }), pipeline: ship };
    const wrote = { port: "out", repeated: false, port_type: "markdown", missing: false, files: [{ path: "a/iter-1/out/output.md", exists: true, size: 1200, frontmatter: null }] };
    await openShell("#/runs/r1", { ...WORLD, runs: { r1 }, before: (d) => d.on("GET /runs/r1/nodes/a/io", { inputs: [], outputs: [wrote], live: [] }) });
    for (const id of ["a", "b"]) {
      await pick({ kind: "node", id });
      const box = document.querySelector<HTMLElement>("#right")!;
      seen.push([...look(box)!.filter((line) => /· .›|Terminal|Transcript/.test(line)), [...box.querySelectorAll("a[href*=review]")].map((link) => link.getAttribute("href"))]);
    }
    // One view at a time: what it did, or how it is set.
    const views = () => ["run", "edit"].filter((view) => !document.querySelector(`[data-testid=inspector-pane-${view}]`)!.closest("[hidden]"));
    seen.push(views());
    await click(control("tab", "Config"));
    seen.push(views());
    // What it wrote, and what began the Run, in a window: a Run without a name is told by its id, which two Runs of a pipeline do not share.
    await click(control("tab", "Run"));
    for (const [id, button] of [["a", "Open out"], ["start", "View as markdown"]]) {
      await pick({ kind: "node", id });
      await click(within(document.querySelector<HTMLElement>("#right")!).getAllByRole("button", { name: button })[0]);
      await settle(300);
      seen.push(look("artifact-meta"));
      await press("Escape");
    }
    seen.push(no_repo ? "with no repository" : "in a repository");
    await closeShell();
  }
  expect(seen).toEqual([
    [
      "Writer‹Writer · a›",
      "[on <square-terminal> Terminal] [off <messages-square> Conversation]",
      "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
      ["/runs/r1/review?from=tip&to=live%3Aa"],
    ],
    [
      "Reader‹Reader · b›",
      "[on <square-terminal> Terminal] [<messages-square> Conversation]",
      "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript› [<network> Orchestration]‹Child runs›",
      ["/runs/r1/review?from=tip&to=live%3Ab"],
    ],
    ["run"],
    ["edit"],
    ["r1 · markdown · 1.2 kB‹a/iter-1/out/output.md›"],
    ["r1 · markdown‹_input/output.md›"],
    "in a repository",
    [
      "Writer‹Writer · a›",
      "[on <square-terminal> Terminal] [off <messages-square> Conversation]",
      "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
      [],
    ],
    [
      "Reader‹Reader · b›",
      "[on <square-terminal> Terminal] [<messages-square> Conversation]",
      "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript› [<network> Orchestration]‹Child runs›",
      [],
    ],
    ["run"],
    ["edit"],
    ["r1 · markdown · 1.2 kB‹a/iter-1/out/output.md›"],
    ["r1 · markdown‹_input/output.md›"],
    "with no repository",
  ]);
});

it("says that a Run is archived when its pipeline is gone too", async () => {
  await openShell("#/runs/r1", { ...WORLD, runs: { r1: run("r1", "completed", "completed", { status: "archived" }), r2: run("r2", "completed", "completed") }, before: (d) => ["r1", "r2"].forEach((id) => d.on(`GET /runs/${id}/pipeline`, refuse("the pipeline is gone", 404))) });
  expect(pane()).toEqual(["<archive> Run archived"]);
  await follow("#/runs/r2");
  expect(pane()).not.toContain("<archive> Run archived");
});

it("lands on a Run once it is there, and leaves the one on screen alone meanwhile", async () => {
  const wait = held(null);
  await openShell("#/runs/r1/nodes/a", WORLD);
  const answer = WORLD.runs!.r2.run;
  daemon.on("GET /runs/r2", () => wait.answer().then(() => answer));
  const at = () => [useEditStore.getState().activeTabId, useEditStore.getState().selection.id, window.location.hash];
  await follow("#/runs/r2");
  const seen: unknown[] = [at()];
  wait.release();
  await settle(1000);
  seen.push(at());
  expect(seen).toEqual([["__run__r1", "a", "#/runs/r2"], ["__run__r2", "b", "#/runs/r2"]]);
  // The same when it is the pipeline of the Run that comes last: its node is not selected in the tab of the other.
  await closeShell();
  const late = held(null);
  await openShell("#/runs/r1", WORLD);
  daemon.on("GET /runs/r2/pipeline", () => late.answer().then(() => ({ id: "r2", scope: "run", pipeline: ship, prompts: {} })));
  await follow("#/runs/r2");
  await settle(1000);
  const meanwhile = at();
  late.release();
  await settle(1000);
  expect([meanwhile, at()]).toEqual([["__run__r1", null, "#/runs/r2"], ["__run__r2", "b", "#/runs/r2"]]);
});

it("leaves an address alone until the page can follow it, and says that the node is not there yet", async () => {
  const wait = held(null);
  await openShell("#/pipelines/instance/ship", { ...WORLD, before: (d) => d.on("GET /pipelines/ship", () => wait.answer()) });
  const seen: unknown[] = [[window.location.hash, useEditStore.getState().activeTabId]];
  await closeShell();
  await openShell("#/runs/r1/nodes/a", WORLD);
  daemon.on("GET /runs/r2", () => wait.answer());
  await follow("#/runs/r2/nodes/a");
  seen.push([window.location.hash, useEditStore.getState().activeTabId, pane()]);
  await pick({ kind: "node", id: "b" });
  seen.push([useEditStore.getState().activeTabId, pane()]);
  expect(seen).toEqual([
    ["#/pipelines/instance/ship", null],
    [
      "#/runs/r2/nodes/a",
      "__run__r1",
      ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "[<rotate-ccw> Retry] [off <square> Stop]", "<circle-check: Completed> Completed"],
    ],
    ["__run__r1", ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "[<play> Start] [off <square> Stop]", "<circle: Pending> Pending"]],
  ]);
});
