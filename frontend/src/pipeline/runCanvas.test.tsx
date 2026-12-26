import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useOrchestrationFocus } from "../run/store/orchestrationFocus";
import { resetAppearance } from "../hooks/useAppearance";
import { COMPACT_NODES_STORAGE_KEY } from "../lib/compactNodes";
import { ELEMENTS_STORAGE_KEY } from "../lib/appearance";
import type { ReviewComment } from "../shared/generated/ReviewComment";
import type { RunState } from "../shared/generated/RunState";
import { dragCard, hit, middle, nodeEl, pull, rim, within } from "../test/canvasPage";
import { cards, changed, daemon, openEditor, picked, playOf, startEditor, stopEditor, store, tab, toasts, wires } from "../test/editor";
import { end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import { clock, runOf, spent, step } from "../test/runs";
import { at, click, look, press, settle, shown, why } from "../test/steps";
import { consumeTerminalFocus } from "../session/model/terminalFocusIntent";
import { refuse } from "../test/workspaceDaemon";

/** The panel of a Run's node has its own scenarios, with its terminal: here, which node it opens on. */
const NodePanel = vi.hoisted(() => ({ default: ({ node }: { node: { node_id: string } }) => `the panel of ${node.node_id}` }));
vi.mock("../run/components/NodeDetailPanel", () => NodePanel);

/** The shell's window too. */
const Shell = vi.hoisted(() => ({ default: ({ session, runName, onClose }: { session: string; runName: string | null; onClose: () => void }) => <button data-testid="shell" onClick={onClose}>{`${runName} in ${session}`}</button> }));
vi.mock("../session/components/RunShellModal", () => Shell);

beforeEach(startEditor);
afterEach(() => (resetAppearance(), stopEditor()));
const put = (x: number, y: number) => ({ view: { x, y } });
const short = (only?: RegExp) => cards(only).map((c) => c.replace(/‹[^›]*›/g, ""));
const toolbar = () => look("edit-toolbar");
const live = (p: ReturnType<typeof flow>, run: RunState, prompts = {}) => openEditor({ flow: p }, { runs: { r1: { pipeline: p, prompts, run } }, run });

const wide = () => flow(
  [
    start(put(0, 0)),
    node("done", put(0, 100)),
    node("busy", { ...put(300, 100), agent_choice: { mode: "custom", harness: "claude", model: "opus" }, outputs: outputs("x", "y") }),
    node("asks", { ...put(600, 100), interactive: true, isolated_worktree: true }),
    node("queued", put(900, 100)),
    node("later", put(1200, 100)),
    node("broke", { ...put(0, 300), type: "script", outputs: [] }),
    node("skipped", put(300, 300)),
    node("demand", { ...put(600, 300), on_demand: true }),
    node("again", { ...put(900, 300), on_demand: true }),
    node("cut", { ...put(1200, 300), agent_choice: { mode: "profile", profile_id: "zed" } }),
    node("old", put(0, 500)),
    node("stopped", put(300, 500)),
    end(put(600, 500)),
  ],
  ["start.prompt>done.in", "done.out>busy.in", "busy.x+y>asks.in"],
);
const all = () => ({
  done: step("completed", { harness: "opencode", cost: spent(0.42), iter: 2, iterations: [{ iter: 1 }, { iter: 2 }] as never }),
  busy: step("running", { harness: "claude", cost: spent(1.25, { form: "derived" }) }),
  asks: step("awaiting_user", { isolated_worktree: false, cost: spent(null, { unavailable_reasons: ["no transcript"] }) }),
  queued: step("waiting"),
  later: step("pending"),
  broke: step("failed", { completed_at: clock("09:50").replace("00Z", "30.673Z") }),
  skipped: step("skipped"),
  again: step("completed"),
  cut: step("interrupted"),
  old: step("stale"),
  stopped: step("stopped", { completed_at: null }),
});

it("draws every state of a node, its time and its cost, and follows the Run", async () => {
  const page = await live(wide(), runOf(all()));
  const first = short();
  await settle(61000);
  const minute = short(/^(busy|asks|done)$/);
  for (const id of ["demand", "skipped", "busy"]) playOf(nodeEl(id))?.querySelector("button")!.click();
  await settle(300);
  const played = daemon.sent();
  // Its ▶ does not pick the card, a click on the card does.
  expect(picked()).toBe("none");
  await click(nodeEl("skipped"));
  expect(picked()).toBe("node skipped");
  await page.run(runOf({ ...all(), busy: step("completed"), asks: step("completed") }, { status: "completed" }));
  expect([first, minute, played, short(/^(start|busy|asks|end)$/), daemon.sent()]).toEqual([
    [
      "start @0,0 80x24 | <play> Start / ",
      "done @0,100 208x49 st=done status=completed | <bot: Agent> DONE <circle-check: Completed> / <timer> 8m 0s <coins> $0.4200",
      "busy @300,100 208x49 st=running status=running | <bot: Agent> <sliders-horizontal: Custom agent> BUSY <loader-circle: Running> / <timer> 10m 0s <coins> ~$1.25",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS <circle-question-mark: Awaiting you> / <timer> 10m 0s <coins> ·",
      "queued @900,100 208x49 status=waiting | <bot: Agent> QUEUED <hourglass: Waiting> / <timer> · <coins> ·",
      "later @1200,100 208x49 status=pending | <bot: Agent> LATER <circle: Pending> / <timer> · <coins> ·",
      "broke @0,284 208x49 st=failed status=failed | <square-terminal: Script> BROKE <circle-x: Failed> / <timer> 31s <coins> ·",
      "skipped @300,284 208x49 st=skipped status=skipped | <bot: Agent> SKIPPED <circle-arrow-right: Skipped> / <timer> · <coins> · / [<play> Run SKIPPED again]",
      "demand @600,284 208x49 status=pending idle | <bot: Agent> DEMAND <circle: Pending> / <timer> · <coins> · / [<play> Start DEMAND]",
      "again @900,284 208x49 st=done status=completed | <bot: Agent> AGAIN <circle-check: Completed> / <timer> 8m 0s <coins> ·",
      "cut @1200,284 208x49 st=awaiting status=interrupted | <bot: Agent> <triangle-alert: Missing agent profile> CUT <circle-slash: Interrupted> / <timer> 8m 0s <coins> ·",
      "old @0,468 208x49 st=skipped status=stale | <bot: Agent> OLD <clock: Stale> / <timer> 8m 0s <coins> ·",
      "stopped @300,468 208x49 st=skipped status=stopped | <bot: Agent> STOPPED <circle-stop: Stopped> / <timer> · <coins> ·",
      "end @600,468 80x24 | <square> End",
    ],
    [
      "done @0,100 208x49 st=done status=completed | <bot: Agent> DONE <circle-check: Completed> / <timer> 8m 0s <coins> $0.4200",
      "busy @300,100 208x49 st=running status=running | <bot: Agent> <sliders-horizontal: Custom agent> BUSY <loader-circle: Running> / <timer> 11m 1s <coins> ~$1.25",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS <circle-question-mark: Awaiting you> / <timer> 11m 1s <coins> ·",
    ],
    ["POST /runs/r1/nodes/demand/start"],
    [
      "start @0,0 80x24 reached | <play> Start / ",
      "busy @300,100 208x49 st=done status=completed | <bot: Agent> <sliders-horizontal: Custom agent> BUSY <circle-check: Completed> / <timer> 8m 0s <coins> ·",
      "asks @600,100 208x49 st=done status=completed | <user-round: Interactive agent> ASKS <circle-check: Completed> / <timer> 8m 0s <coins> ·",
      "end @600,468 80x24 reached | <square> End <circle-check: Reached>",
    ],
    [],
  ]);
});

it("greys the cards while a Runner prepares the Run, and says what the Run waits for", async () => {
  const page = await live(wide(), runOf(all(), { status: "preparing", runner_name: "Big one", preparation: { runner: "k1", runner_name: "Big one", phase: "clone" as never } }));
  const pane = () => [document.querySelector("[data-preparing]") !== null, ...look("canvas")!.slice(0, 3)];
  const seen = [pane()];
  for (const over of [{ status: "waiting_for_runner", queue_rank: 2 }, { waiting_for_started_nodes: 1, wait_for_started_nodes: true }, { status: "awaiting_user", set_aside: { since: clock("08:00"), runner_name: "Big one", phase: "set_aside" } }] as Partial<RunState>[]) {
    await page.run(runOf(all(), over));
    seen.push([...pane(), ...short(/^(asks|start|end)$/)]);
  }
  const aside = [];
  for (const phase of ["set_aside", "waiting", "resuming"]) {
    await page.run(runOf({ ...all(), asks: step("awaiting_user", { set_aside: true }) }, { status: "awaiting_user", set_aside: { since: clock("08:00"), runner_name: "Big one", phase } as never }));
    aside.push([phase, ...cards(/^asks$/)]);
  }
  expect(aside).toEqual([
    [
      "set_aside",
      "asks @600,100 208x67 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS‹ASKS› <circle-question-mark: Awaiting you> / <timer> 10m 0s‹Elapsed: 10m 0s› <coins> ·‹Cost› / set aside · awaiting you‹Set aside at 08:00 · its place on Big one given back · an answer resumes it›",
    ],
    [
      "waiting",
      "asks @600,100 208x67 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS‹ASKS› <circle-question-mark: Awaiting you> / <timer> 10m 0s‹Elapsed: 10m 0s› <coins> ·‹Cost› / set aside · awaiting you‹Set aside at 08:00 · its place on Big one given back · an answer resumes it›",
    ],
    [
      "resuming",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS‹ASKS› <circle-question-mark: Awaiting you> / <timer> 10m 0s‹Elapsed: 10m 0s› <coins> ·‹Cost›",
    ],
  ]);
  expect(seen).toEqual([
    [
      true,
      "<loader-circle> Preparing on Big one · clone…‹Nothing has started yet. The first node starts by itself when the repository is ready. You can leave this page: the Run keeps preparing.›",
      "[<pencil> Edit] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      "<icon> <icon> <icon> <icon>",
    ],
    [
      false,
      "<hourglass> Waiting for a Runner · 2nd in line‹Nothing has started yet. It starts by itself, in order of creation, when a Runner that can carry it has a free place.›",
      "[<pencil> Edit] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      "<icon> <icon> <icon> <icon>",
      "start @0,0 80x24 | <play> Start / ",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS <circle-question-mark: Awaiting you> / <timer> 10m 0s <coins> ·",
      "end @600,468 80x24 | <square> End",
    ],
    [
      false,
      "<loader-circle> Reached End, waiting for 1 started node‹The run ends when they are done›",
      "[<pencil> Edit] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      "<icon> <icon> <icon> <icon>",
      "start @0,0 80x24 reached | <play> Start / ",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS <circle-question-mark: Awaiting you> / <timer> 10m 0s <coins> ·",
      "end @600,468 80x24 reached | <square> End <circle-check: Reached>",
    ],
    [
      false,
      "<moon> Set aside since 08:00 · 1 node awaits you · it takes no place; an answer resumes it‹Its sessions stopped while it waited for you, and its place on the Runner was given back. An answer resumes it, with its conversation and its files.›",
      "[<pencil> Edit] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      "<icon> <icon> <icon> <icon>",
      "start @0,0 80x24 | <play> Start / ",
      "asks @600,100 208x49 st=awaiting status=awaiting_user | <user-round: Interactive agent> ASKS <circle-question-mark: Awaiting you> / <timer> 10m 0s <coins> ·",
      "end @600,468 80x24 | <square> End",
    ],
  ]);
});

const seeks = async (elements: Record<string, boolean>, compact = false) => {
  localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify(elements));
  localStorage.setItem(COMPACT_NODES_STORAGE_KEY, String(compact));
  await act(async () => window.dispatchEvent(new StorageEvent("storage", { key: ELEMENTS_STORAGE_KEY })));
  await settle(100);
};
const CELLS = ["agent", "iteration", "elapsed", "cost", "isolation", "loop", "profile"];

it("draws the cards with what the reader wants on them, the rest of the drawing moved up or down", async () => {
  const p = flow([node("a", { ...put(0, 0), isolated_worktree: true, agent_choice: { mode: "custom", harness: "claude", model: "opus" } }), node("b", { ...put(0, 200), agent_choice: { mode: "profile", profile_id: "zed" }, orchestrator: true }), node("c", put(0, 400))], ["a.out>b.in", "b.out>c.in"], {
    loops: [{ id: "one", kind: "bounded", members: ["a"], max_iter: 3 }, { id: "two", kind: "bounded", members: ["b", "c"], max_iter: 2 }],
    notes: [{ id: "n", content: "hi", ...put(300, 400) }],
  });
  await live(p, runOf({ a: step("completed", { harness: "claude", cost: spent(1) }), b: step("running", { harness: "nobody", cost: spent(2) }), c: step("pending", { isolated_worktree: true }) }));
  daemon.on("GET /runs/r1/children", { run_id: "r1", nodes: [{ node_id: "b", children: ["completed", "running", "running"].map((status, i) => ({ run_id: `k${i}`, pipeline_name: "p", status, stalled: false })) }] });
  await act(async () => store().openPipeline("flow"));
  await act(async () => store().openRunPipeline("r1"));
  await settle(100);
  const seen: unknown[] = [["by default", ...cards(), ...wires()]];
  const everything = Object.fromEntries(CELLS.map((c) => [`run.canvas.${c}`, true]));
  await seeks(everything);
  seen.push(["everything", ...cards(), ...wires()]);
  await seeks(Object.fromEntries(CELLS.map((c) => [`run.canvas.${c}`, false])));
  seen.push(["nothing", ...cards(), ...wires()]);
  expect(document.querySelector(".cv-n__grid")).toBeNull();
  await seeks(Object.fromEntries(CELLS.map((c) => [`run.canvas.${c}`, c === "elapsed"])));
  seen.push(["its time alone", ...cards(/^a$/)]);
  await seeks(everything, true);
  seen.push(["one line", ...cards(), ...wires()]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  seen.push(["edited for itself", ...cards(/^[a-c]$/)]);
  await act(async () => store().openPipeline("flow"));
  await settle(100);
  seen.push(["the template", ...cards(/^[a-c]$/)]);
  expect([seen, daemon.sent()]).toEqual([
    [
      [
        "by default",
        "region-two @-20,158 248x279 | ",
        "region-chrome-two @-20,158 248x279 | [<repeat> 1/2]‹Loop region two · 1/2›",
        "a @0,0 208x49 st=done status=completed | <bot: Agent> <sliders-horizontal: Custom agent> A‹A› ↻ 1/3‹Loop region› <circle-check: Completed> / <timer> 8m 0s‹Elapsed: 8m 0s› <coins> $1.00‹Cost: $1.00›",
        "b @0,184 208x71 orch st=running status=running | <network: Orchestrator> <triangle-alert: Missing agent profile> B‹B› <loader-circle: Running> / <timer> 10m 0s‹Elapsed: 10m 0s› <coins> $2.00‹Cost: $2.00› / [3 runs 1‹1 finished child run› 2‹2 running child runs›]",
        "c @0,368 208x49 status=pending | <bot: Agent> C‹C› <circle: Pending> / <timer> ·‹Elapsed› <coins> ·‹Cost›",
        "n @300,368 200x40 | <sticky-note: Note> / hi",
        "e-0 a>b 208,24 238,24 240,24 240,180 -30,180 -30,208 0,208",
        "e-1 b>c 208,208 238,208 240,208 240,360 -30,360 -30,392 0,392",
      ],
      [
        "everything",
        "region-two @-20,174 248x312 | ",
        "region-chrome-two @-20,174 248x312 | [<repeat> 1/2]‹Loop region two · 1/2›",
        "a @0,0 208x65 st=done status=completed | <bot: Agent> <sliders-horizontal: Custom agent> A‹A› <git-fork: Isolated worktree>‹Isolated worktree› ↻ 1/3‹Loop region› <circle-check: Completed> / <icon> opus‹claude · opus: opus› <repeat> ×1‹Iteration: ×1› <timer> 8m 0s‹Elapsed: 8m 0s› <coins> $1.00‹Cost: $1.00›",
        "b @0,200 208x87 orch st=running status=running | <network: Orchestrator> <triangle-alert: Missing agent profile> B‹B› <loader-circle: Running> / N profile‹Missing profile zed: profile› <repeat> 1‹Iteration: 1› <timer> 10m 0s‹Elapsed: 10m 0s› <coins> $2.00‹Cost: $2.00› / [3 runs 1‹1 finished child run› 2‹2 running child runs›]",
        "c @0,400 208x65 status=pending | <bot: Agent> C‹C› <git-fork: Isolated worktree>‹Isolated worktree› <circle: Pending> / <bot> inherit‹Inherits the run agent: inherit› <repeat> ·‹Iteration› <timer> ·‹Elapsed› <coins> ·‹Cost›",
        "n @300,400 200x40 | <sticky-note: Note> / hi",
        "e-0 a>b 208,33 238,33 240,33 240,180 -30,180 -30,244 0,244",
        "e-1 b>c 208,244 238,244 240,244 240,390 -30,390 -30,433 0,433",
      ],
      [
        "nothing",
        "region-two @-20,135 248x233 | ",
        "region-chrome-two @-20,135 248x233 | [<repeat> 1/2]‹Loop region two · 1/2›",
        "a @0,0 208x26 st=done status=completed | <bot: Agent> A‹A› <circle-check: Completed>",
        "b @0,161 208x48 orch st=running status=running | <network: Orchestrator> <triangle-alert: Missing agent profile> B‹B› <loader-circle: Running> / [3 runs 1‹1 finished child run› 2‹2 running child runs›]",
        "c @0,322 208x26 status=pending | <bot: Agent> C‹C› <circle: Pending>",
        "n @300,315 200x40 | <sticky-note: Note> / hi",
        "e-0 a>b 208,13 238,13 240,13 240,150 -30,150 -30,174 0,174",
        "e-1 b>c 208,174 238,174 240,174 240,300 -30,300 -30,335 0,335",
      ],
      [
        "its time alone",
        "a @0,0 208x49 st=done status=completed | <bot: Agent> A‹A› <circle-check: Completed> / <timer> 8m 0s‹Elapsed: 8m 0s›",
      ],
      [
        "one line",
        "region-two @0,139 208x241 | ",
        "region-chrome-two @0,139 208x241 | [<repeat> 1/2]‹Loop region two · 1/2›",
        "a @20,0 168x30 st=done status=completed compact | <bot: Agent> A‹A› <circle-check: Completed>",
        "b @20,165 168x52 orch st=running status=running compact | <network: Orchestrator> B‹B› <loader-circle: Running> / [3 runs 1‹1 finished child run› 2‹2 running child runs›]",
        "c @20,330 168x30 status=pending compact | <bot: Agent> C‹C› <circle: Pending>",
        "n @300,327 200x40 | <sticky-note: Note> / hi",
        "e-0 a>b 188,15 218,15 240,15 240,150 -10,150 -10,180 20,180",
        "e-1 b>c 188,180 218,180 240,180 240,300 -10,300 -10,345 20,345",
      ],
      [
        "edited for itself",
        "a @0,0 208x65 st=done status=completed | <bot: Agent> <sliders-horizontal: Custom agent> A‹A› <git-fork: Isolated worktree>‹Isolated worktree› ↻ 1/3‹Loop region› <circle-check: Completed> / <icon> opus‹claude · opus: opus› <repeat> ×1‹Iteration: ×1› <timer> 8m 0s‹Elapsed: 8m 0s› <coins> $1.00‹Cost: $1.00›",
        "b @0,200 208x87 orch st=running status=running | <network: Orchestrator> <triangle-alert: Missing agent profile> B‹B› <loader-circle: Running> / N profile‹Missing profile zed: profile› <repeat> 1‹Iteration: 1› <timer> 10m 1s‹Elapsed: 10m 1s› <coins> $2.00‹Cost: $2.00› / [3 runs 1‹1 finished child run› 2‹2 running child runs›]",
        "c @0,400 208x65 status=pending | <bot: Agent> C‹C› <git-fork: Isolated worktree>‹Isolated worktree› <circle: Pending> / <bot> inherit‹Inherits the run agent: inherit› <repeat> ·‹Iteration› <timer> ·‹Elapsed› <coins> ·‹Cost›",
      ],
      [
        "the template",
        "a @0,0 208x65 | <bot: Agent> <sliders-horizontal: Custom agent> A‹A› <git-fork: Isolated worktree>‹Isolated worktree› ↻ max 3‹Loop region› / <bot> opus‹claude · opus: opus› <git-fork> isolated‹Worktree: isolated› <file-text: markdown> out‹out · markdown›",
        "b @0,200 208x65 orch | <network: Orchestrator> <triangle-alert: Missing agent profile> B‹B› / <network> profile‹Missing profile zed: profile› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
        "c @0,400 208x65 | <bot: Agent> C‹C› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      ],
    ],
    [],
  ]);
});

it("opens an orchestrator's child runs from its card", async () => {
  await openEditor({}, { runs: { r1: { pipeline: flow([node("a", put(0, 0))]), prompts: {}, run: {} } }, run: runOf({ a: step("running") }), before: (d) => d.on("GET /runs/r1/children", { run_id: "r1", nodes: [{ node_id: "a", children: [{ run_id: "k1", pipeline_name: "child", status: "failed", stalled: false }] }] }) });
  const card = cards();
  // Its name, cut when it is long, whole on hover.
  expect(nodeEl("a").querySelector<HTMLElement>(".cv-n__name")!.title).toBe("A");
  await click(nodeEl("a").querySelector(".cv-n__runs")!);
  await settle(300);
  expect([card, picked(), look("pane"), useOrchestrationFocus.getState().request]).toEqual([
    [
      "a @0,0 208x71 st=running status=running | <bot: Agent> A‹A› <loader-circle: Running> / <timer> 10m 0s‹Elapsed: 10m 0s› <coins> ·‹Cost› / [1 run 1‹1 failed child run›]",
    ],
    "node a",
    ["[on <play> Run]‹Run› [<lock> Config]‹Config›", "[<panel-right-close> Collapse the node panel]", "the panel of a"],
    { runId: "r1", nodeId: "a", nonce: expect.any(Number) },
  ]);
});

const rounds = () => flow([node("a", put(0, 0)), node("b", put(0, 200)), node("c", put(300, 0)), node("d", put(600, 0)), node("e", put(600, 200))], ["a.out>b.in"], {
  loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3, max_cost_usd: 5 }, { id: "solo", kind: "bounded", members: ["c"], max_iter: 2, max_cost_usd: 1 }, { id: "each", kind: "collection", members: ["d", "e"], over: "files" }],
});
const cost = (usd: number, cap_usd?: number) => ({ usd, estimated: false, partial: false, executions: 1, readable_executions: 1, members: [], cap_usd });
const lap = (iter: number) => step("running", { iter });

it("counts the laps and the money of a loop, and offers a way out when it is stuck", async () => {
  const nodes = () => ({ a: lap(2), b: lap(1), c: lap(2), d: lap(1), e: lap(2) });
  const page = await live(rounds(), runOf(nodes(), { loop_costs: { review: cost(3.9, 5), solo: cost(0.85, 1), each: cost(2) } as never, collection_states: { each: { region_id: "each", total_items: 4, done: false, entry: "d", members: ["d", "e"] } } }));
  const loops = () => short(/^(region-chrome-.*|c)$/);
  // What a budget turns amber and spent laps turn red: a loop's frame, its corner, the badge of a loop of one node.
  const tints = () => [...document.querySelectorAll<HTMLElement>(".cv-region, .cv-region__corner, .cv-n__loop")]
    .filter((el) => el.matches("[data-budget], [data-exhausted]")).map((el) => `${el.matches("[data-budget]") ? "amber" : "red"} ${/(corner|loop|region)$/.exec(el.className)![0]}`);
  const seen: unknown[] = [["under way", ...loops()], ["on hover", ...cards(/^region-chrome-/).map((c) => /\[[^\]]*\]‹(.*?)›/s.exec(c)?.[1])]];
  await page.run(runOf(nodes(), { loop_costs: { review: cost(4, 5) } as never }));
  seen.push(["four fifths spent, the list not read yet", ...loops()]);
  for (const [what, max] of [["a cap raised on the Run", 8], ["a cap taken off it", null]] as const) {
    await page.run(runOf(nodes(), { loop_costs: { review: cost(4, 5) } as never, region_max_cost_overrides: { review: max } }));
    seen.push([what, ...short(/^region-chrome-review$/)]);
  }
  // A list takes no cap, whatever the Run says of it.
  await page.run(runOf(nodes(), { loop_costs: { each: cost(4) } as never, region_max_cost_overrides: { each: 5 } }));
  seen.push(["a list with a cap", ...short(/^region-chrome-each$/)]);
  // An older daemon parks a Run without naming its loop: the one that is out of laps shows it.
  await page.run(runOf({ ...nodes(), a: lap(3) }, { status: "awaiting_user", awaiting_reason_code: "region_exhausted" }));
  seen.push(["out of laps, unnamed", ...short(/^region-chrome-review$/)]);
  await page.run(runOf(nodes(), { status: "awaiting_user", awaiting_reason_code: "region_exhausted" }));
  seen.push(["unnamed, laps left", ...short(/^region-chrome-review$/)]);
  // The last lap allowed is under way: the loop is not stuck yet.
  await page.run(runOf({ ...nodes(), a: lap(3) }));
  seen.push(["last lap", ...short(/^region-chrome-review$/), ...tints()]);
  // A Retry upstream of the loop opened its next lap with more of them allowed, its nodes not run again yet.
  const raised = { region_max_iter_overrides: { review: 5 }, loop_states: { review: { loop_node_id: "review", current_iter: 3, max_iter: 5, break_received: false, done: false } } };
  for (const over of [{}, { status: "awaiting_user", awaiting_reason_code: "region_exhausted" }] as const) {
    await page.run(runOf({ d: lap(1), e: lap(2) }, { ...raised, ...over }));
    seen.push(["more laps allowed on the Run", ...short(/^region-chrome-review$/)]);
  }
  // A lap that failed or still runs shows until the list is over, not the end of the last one.
  for (const [laps, done] of [["interrupted completed", false], ["running completed", false], ["completed completed", false], ["interrupted completed", true]] as const) {
    const iterations = laps.split(" ").map((status, i) => ({ iter: i + 1, status, started_at: null, completed_at: null })) as never;
    await page.run(runOf({ ...nodes(), d: step("completed", { iter: 2, iterations }) }, { collection_states: { each: { region_id: "each", total_items: 2, done, entry: "d", members: ["d", "e"] } } }));
    seen.push([laps, done ? "over" : "open", nodeEl("d").querySelector<HTMLElement>(".cv-n")!.dataset.status]);
  }
  // A lap that still runs shows whatever the one before ended on; without a list, only the last one counts.
  const two = (...ends: string[]) => ends.map((status, i) => ({ iter: i + 1, status, started_at: null, completed_at: null })) as never;
  const shows = async (own: "running" | "completed", lists: object) => {
    await page.run(runOf({ ...nodes(), d: step(own, { iter: 2, iterations: two("failed", own) }) }, { collection_states: lists as never }));
    return nodeEl("d").querySelector<HTMLElement>(".cv-n")!.dataset.status;
  };
  expect([await shows("running", { each: { region_id: "each", total_items: 2, done: false, entry: "d", members: ["d", "e"] } }), await shows("completed", {})]).toEqual(["running", "completed"]);
  await page.run(runOf({ ...nodes(), a: lap(3) }, { status: "awaiting_user", awaiting_reason_code: "region_exhausted", awaiting_region_id: "review" }));
  // Red on the loop that is stuck, and on it alone.
  seen.push(["out of laps", ...loops(), tints()]);
  await click("loop-region-route-from-manager");
  seen.push([daemon.sent(), picked()]);
  await page.run(runOf(nodes(), { status: "awaiting_user", awaiting_reason_code: "region_budget_exhausted", awaiting_region_id: "review", loop_costs: { review: cost(5.2, 5) } as never }));
  seen.push(["out of money", ...loops(), tints()]);
  await click("loop-region-end");
  seen.push([daemon.sent(), picked()]);
  // Pipeline info, open over the canvas, gives way to the cap to raise.
  await click("toolbar-info");
  expect([shown("info-tab"), shown("region-inspector")]).toEqual([true, false]);
  await click("loop-region-raise-cap");
  await settle(300);
  seen.push([picked(), tab().runEditing, toolbar(), look("pane")]);
  await page.run(runOf(nodes(), { status: "awaiting_user", awaiting_reason_code: "region_budget_exhausted", awaiting_region_id: "solo", loop_costs: { solo: cost(1.2, 1) } as never }));
  seen.push(["a loop of one node", ...loops(), tints()]);
  expect(seen).toEqual([
    [
      "under way",
      "region-chrome-review @-20,-26 248x279 | [<repeat> 2/3 · $3.90 / $5]",
      "region-chrome-each @580,-26 248x279 | [<split> 2/4 items · $2.00]",
      "c @300,0 208x49 st=running status=running warn | <bot: Agent> C ↻ 2/2 · $0.8500 / $1 <loader-circle: Running> / <timer> 10m 0s <coins> ·",
    ],
    [
      "on hover",
      "Loop region review · 2/3⏎Loop cost, laps 1–2: Reported by the harness in dollars per message (conversion constant 1.0) — not an estimate, not re-derived from tokens.",
      "Collection region each · 2/4 items⏎Loop cost, 2 items: Reported by the harness in dollars per message (conversion constant 1.0) — not an estimate, not re-derived from tokens.",
    ],
    [
      "four fifths spent, the list not read yet",
      "region-chrome-review @-20,-26 248x279 warn | [<repeat> 2/3 · $4.00 / $5]",
      "region-chrome-each @580,-26 248x279 | [<split> 2 items]",
      "c @300,0 208x49 st=running status=running | <bot: Agent> C ↻ 2/2 · ≤ $1 <loader-circle: Running> / <timer> 10m 0s <coins> ·",
    ],
    ["a cap raised on the Run", "region-chrome-review @-20,-26 248x279 | [<repeat> 2/3 · $4.00 / $8]"],
    ["a cap taken off it", "region-chrome-review @-20,-26 248x279 | [<repeat> 2/3 · $4.00]"],
    ["a list with a cap", "region-chrome-each @580,-26 248x279 | [<split> 2 items · $4.00]"],
    ["out of laps, unnamed", "region-chrome-review @-20,-26 248x307 | [<repeat> 3/3 · ≤ $5] / exhausted · unrouted[Route from manager]"],
    ["unnamed, laps left", "region-chrome-review @-20,-26 248x279 | [<repeat> 2/3 · ≤ $5]"],
    ["last lap", "region-chrome-review @-20,-26 248x279 | [<repeat> 3/3 · ≤ $5]"],
    ["more laps allowed on the Run", "region-chrome-review @-20,-26 248x279 | [<repeat> 3/5 · ≤ $5]"],
    ["more laps allowed on the Run", "region-chrome-review @-20,-26 248x279 | [<repeat> 3/5 · ≤ $5]"],
    ["interrupted completed", "open", "interrupted"],
    ["running completed", "open", "running"],
    ["completed completed", "open", "completed"],
    ["interrupted completed", "over", "completed"],
    [
      "out of laps",
      "region-chrome-review @-20,-26 248x307 | [<repeat> 3/3 · ≤ $5] / exhausted · unrouted[Route from manager]",
      "region-chrome-each @580,-26 248x279 | [<split> 2 items]",
      "c @300,0 208x49 status=running st=running | <bot: Agent> C ↻ 2/2 · ≤ $1 <loader-circle: Running> / <timer> 10m 0s <coins> ·",
      ["red region", "red corner"],
    ],
    [[`POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`], "none"],
    [
      "out of money",
      "region-chrome-review @-20,-26 248x307 warn | [<wallet> 2/3 · $5.20 / $5] / budget reached[raise cap] [end region]",
      "region-chrome-each @580,-26 248x279 | [<split> 2 items]",
      "c @300,0 208x49 status=running st=running | <bot: Agent> C ↻ 2/2 · ≤ $1 <loader-circle: Running> / <timer> 10m 0s <coins> ·",
      ["amber region", "amber corner"],
    ],
    [[`POST /runs/r1/commands {"kind":"end_region","region_id":"review"}`], "none"],
    [
      "region review max_cost_usd",
      true,
      [
        "[on <pencil> Finish editing] [<plus> Add] [off <undo2> Undo] [off <redo2> Redo] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      ],
      [
        "<repeat> review‹review› loop · lap 2/3 <pencil>Editing for this run",
        "review · max 3 · ≤ $5",
        "<wallet> Budget reached · Run awaiting you. Raise max_cost_usd and save to run the next lap, or end the region.",
        "[<chevron-down> Loop cost]",
        "$5.20 / $5 104 % of cap · laps 1–2",
        "[<chevron-down> Bound]",
        "max_iter‹Applies live to a running region, never below the lap it is on›",
        "{: 3}",
        "max_cost_usd‹Stops the loop at the next lap once its cost reaches this amount›",
        "$ {no cap: 5} [<x> Remove the cost cap]",
        "<info> Applies live. Saving resumes the Run at the next lap.",
        "[<chevron-down> Members 2]",
        "[A a]‹a› [B b]‹b›",
        "[end region]",
      ],
    ],
    [
      "a loop of one node",
      "region-chrome-review @-20,-26 248x312 | [<repeat> 2/3 · ≤ $5]",
      "region-chrome-each @580,-26 248x312 | [<split> 2 items]",
      "c @300,0 208x83 status=running st=running warn | <bot: Agent> C ↻ 2/2 · $1.20 / $1 <loader-circle: Running> / <bot> inherit <repeat> ×2 <timer> 10m 0s <coins> · / budget reached · awaiting you",
      ["amber loop"],
    ],
  ]);
});

it("draws the value a variable has on the Run, on a condition and on the laps of a loop (CORE-624)", async () => {
  const p = flow([node("a", put(0, 0)), node("b", put(0, 200))], [wire("a.out>b.in", { when: { iter: { gte: "$rounds" } } })], {
    loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: "$rounds" }],
    variables: { rounds: { type: "int", default: 3 } } as never,
  });
  // Parked by an older daemon, which does not name the loop: the one that is out of laps shows it.
  const stuck = (over: Partial<RunState> = {}) => runOf({ a: lap(3), b: lap(3) }, { status: "awaiting_user", awaiting_reason_code: "region_exhausted", ...over });
  const page = await live(p, stuck());
  const drawn = () => [...short(/^region-chrome-review$/), ...wires().filter((line) => /condition/.test(line))];
  const seen: unknown[] = [["by default", ...drawn()]];
  await page.run(stuck({ variables: { rounds: 4 } }));
  seen.push(["launched with 4", ...drawn()]);
  expect(seen).toEqual([
    ["by default", "region-chrome-review @-20,-26 248x307 | [<repeat> 3/3] / exhausted · unrouted[Route from manager]", "  condition @170,165 iter ≥ 3‹iter ≥ 3›"],
    ["launched with 4", "region-chrome-review @-20,-26 248x279 | [<repeat> 3/4]", "  condition @170,165 iter ≥ 4‹iter ≥ 4›"],
  ]);
});

it("names the cap that no variable gives, unless the Run took it off", async () => {
  const p = flow([node("a", put(0, 0)), node("b", put(0, 200))], ["a.out>b.in"], { loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3, max_cost_usd: "$nobody" }] as never });
  const page = await live(p, runOf({ a: lap(1) }));
  const corner = () => short(/^region-chrome-review$/);
  const seen: unknown[] = [corner()];
  await page.run(runOf({ a: lap(1) }, { region_max_cost_overrides: { review: null } as never }));
  seen.push(corner());
  expect(seen).toEqual([["region-chrome-review @-20,-26 248x279 | [<repeat> 1/3 · ≤ $nobody]"], ["region-chrome-review @-20,-26 248x279 | [<repeat> 1/3]"]]);
});

it("keeps the way out of a stuck loop above the cards and the wires, its frame letting clicks through", async () => {
  const p = rounds();
  const page = await live({ ...p, edges: [wire("a.out>b.in", { when: { ok: { eq: true } } }), wire("a.out>c.in", { below_nodes: true })] }, runOf({ a: lap(2), b: lap(1) }));
  await hit(middle("a"));
  await settle(100);
  /** From the bottom up, what is level joined by `=`. */
  const layers = () => {
    const parts: [string, HTMLElement | SVGElement][] = [
      ["frame", nodeEl("region-review")], ["way out", nodeEl("region-chrome-review")], ["card", nodeEl("b")], ["picked card", nodeEl("a")],
      ["wire", document.querySelector<SVGElement>("[data-testid=orthogonal-edge-hit-e-0]")!.closest("svg")!], ["wire below", document.querySelector<SVGElement>("[data-testid=orthogonal-edge-hit-e-1]")!.closest("svg")!],
      ["condition", document.querySelector<HTMLElement>("[data-testid=edge-condition-label-e-0]")!],
    ];
    const height = ([, el]: (typeof parts)[number]) => Number(el.style.zIndex);
    const levels = [...new Set(parts.map(height))].sort((x, y) => x - y);
    return levels.map((level) => parts.filter((part) => height(part) === level).map(([what]) => what).join(" = ")).join(" < ");
  };
  const seen = [layers()];
  await page.run(runOf({ a: lap(3), b: lap(2) }, { status: "awaiting_user", awaiting_reason_code: "region_exhausted", awaiting_region_id: "review" }));
  seen.push(layers());
  expect(seen).toEqual(["frame = card = wire below < picked card < way out = wire < condition", "frame = card = picked card = wire below < wire < condition < way out"]);
  expect(["region-review", "region-chrome-review"].map((id) => [nodeEl(id).style.pointerEvents, nodeEl(id).tabIndex, nodeEl(id).matches(".selectable, .draggable")])).toEqual([["none", -1, false], ["none", -1, false]]);
});

const small = () => flow([start(put(0, 0)), node("a", put(0, 200)), node("b", put(400, 200)), end(put(400, 400))], ["start.prompt>a.in", "a.out>b.in"], { notes: [{ id: "n", content: "hi", ...put(700, 0) }], name: "Flow" });
/** Every gesture that changes a drawing: what each one changed. */
async function handle() {
  const from = nodeEl("a").style.transform;
  await dragCard("a", 40, 40);
  const drag = [...changed(), nodeEl("a").style.transform === from ? "stays" : "moves"];
  // A Run has no shared draft: its Undo and its Redo are those of the tab.
  const lit = (id: string) => shown(id) && look(id)!.join().startsWith("[<");
  const undo = lit("toolbar-undo");
  await dragCard("n", 40, 40);
  const note = changed();
  await pull([rim("b", "bottom"), within("end", 40, 4)]);
  const wired = changed();
  await hit(middle("b"), { button: 2 });
  const menu = look("canvas-context-menu");
  await press("Escape");
  await settle(300);
  await press("z", { ctrlKey: true });
  await settle(100);
  const redo = lit("toolbar-redo");
  return { drag, undo, note, wired, menu, undone: changed(), redo };
}

it("only lets a Run be looked at until it is edited for itself, then asks before it drops an edit", async () => {
  const page = await live(small(), runOf({ a: step("running") }));
  // What the pointer says of a border: a wire may start there, or not.
  const border = () => {
    const rim = nodeEl("a").querySelector<HTMLElement>("[data-handleid=rim-right]")!;
    return `${rim.style.cursor}${rim.matches(".connectable") ? ", takes a wire" : ""}`;
  };
  const locked = [toolbar(), await handle(), cards(/^b$/).length, border()];
  consumeTerminalFocus();
  await hit(middle("b"));
  // A card clicked open gives the keyboard to its terminal.
  expect(consumeTerminalFocus()).toBe(true);
  const seen: unknown[] = [locked, picked()];
  await click("toolbar-edit");
  seen.push(look(document.querySelector("[role=menu]")!));
  await click("toolbar-edit-for-run");
  await settle(300);
  seen.push([toolbar(), await handle(), tab().dirty, border()]);
  await click("toolbar-finish-editing");
  seen.push(look("finish-editing-modal"));
  await press("Escape");
  await settle(300);
  seen.push(["kept", tab().dirty, tab().runEditing, changed()]);
  await click("toolbar-finish-editing");
  await click("finish-editing-discard");
  await settle(300);
  seen.push(["dropped", tab().dirty, tab().runEditing, changed(), daemon.sent()]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  await click("toolbar-finish-editing");
  await settle(300);
  seen.push(["nothing to drop", tab().runEditing, shown("finish-editing-modal")]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  await dragCard("a", 40, 40);
  changed();
  await click("toolbar-finish-editing");
  await click("finish-editing-save");
  await settle(300);
  seen.push(["saved", tab().dirty, tab().runEditing, daemon.sent().map((l) => l.split("\\n")[0])]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await dragCard("a", 40, 40);
  changed();
  await page.run(runOf({}, { status: "archived" }));
  await settle(300);
  seen.push(["archived meanwhile", tab().runEditing, tab().dirty, changed(), toolbar(), await handle()]);
  expect(seen).toEqual([
    [
      [
        "[<pencil> Edit] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      ],
      { drag: ["stays"], undo: false, note: [], wired: [], menu: null, undone: [], redo: false },
      1,
      "default",
    ],
    "node b",
    ["[<pencil>Edit for this run]", "[<external-link>Edit source pipeline]"],
    [
      [
        "[on <pencil> Finish editing] [<plus> Add] [off <undo2> Undo] [off <redo2> Redo] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
      ],
      { drag: ["- a agent A @0,200 out out", "+ a agent A @40,240 out out", "moves"], undo: true, note: [`- note n @700,0 "hi"`, `+ note n @740,40 "hi"`], wired: [
        `+ b.out>end.result {"mode":"manual","source_anchor":{"offset":104,"side":"bottom"},"target_anchor":{"offset":40,"side":"top"},"target_side":"top","waypoints":[{"x":474,"y":295},{"x":474,"y":355},{"x":444,"y":355},{"x":444,"y":370}]}`,
      ], menu: ["[<copy>Duplicate]", "[<file-down>Export as YAML…]", "[<trash2>Delete]"], undone: [
        `- b.out>end.result {"mode":"manual","source_anchor":{"offset":104,"side":"bottom"},"target_anchor":{"offset":40,"side":"top"},"target_side":"top","waypoints":[{"x":474,"y":295},{"x":474,"y":355},{"x":444,"y":355},{"x":444,"y":370}]}`,
      ], redo: true },
      true,
      "crosshair, takes a wire",
    ],
    [
      "Finish editing with unsaved changes?‹Finish editing with unsaved changes?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Your changes to this run are not saved. Finishing without saving throws them away; the run keeps its current pipeline.",
      "[Keep editing] [Discard changes] [Save for this run]",
    ],
    ["kept", true, true, []],
    ["dropped", false, false, ["- a agent A @40,240 out out", `- note n @740,40 "hi"`, "+ a agent A @0,200 out out", `+ note n @700,0 "hi"`], []],
    ["nothing to drop", false, false],
    ["saved", false, false, [`PUT /runs/r1/pipeline {"yaml":"name: Flow`]],
    [
      "archived meanwhile",
      false,
      false,
      [
        "- a agent A @80,280 out out",
        "- b agent B @400,200 out out",
        `+ a agent A @40,240 out out {"isolated_worktree":false}`,
        `+ b agent B @400,200 out out {"isolated_worktree":false}`,
      ],
      ["[<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<search> Search the Run's transcripts] [<info> Pipeline info]"],
      { drag: ["stays"], undo: false, note: [], wired: [], menu: null, undone: [], redo: false },
    ],
  ]);
});

it("opens the pipeline a Run came from", async () => {
  const seen: unknown[] = [];
  const page = await openEditor({ flow: small(), other: flow([], [], { name: "other" }) }, { runs: { r1: { pipeline: small(), prompts: {}, run: { pipeline_id: "flow" } } }, run: runOf({}, { pipeline_id: "other", pipeline_name: "other" }) });
  const source = async (what: string) => {
    await act(async () => store().openRunPipeline("r1"));
    await click("toolbar-edit");
    await click("toolbar-edit-source");
    await settle(300);
    seen.push([what, tab().id, toasts()]);
  };
  await source("as the Run recorded it");
  daemon.on("GET /runs/r1/pipeline/overwrite-preview", refuse("no such route", 404));
  await source("as its launch said, on an older daemon");
  await page.run(runOf({}, { pipeline_name: "flow" }));
  await source("by its name, when nothing else says");
  expect(seen).toEqual([["as the Run recorded it", "flow", []], ["as its launch said, on an older daemon", "other", []], ["by its name, when nothing else says", "flow", []]]);
});

it("offers three ways on from a finished Run", async () => {
  const page = await live(small(), runOf({ a: step("completed") }, { status: "completed", name: "My run" }));
  const seen: unknown[] = [toolbar()];
  await click("toolbar-reopen");
  seen.push(daemon.sent());
  daemon.on("POST /runs/r1/commands", refuse("the Run is live again", 409));
  await click("toolbar-reopen");
  seen.push(daemon.sent(), toasts());
  daemon.on("POST /runs/r1/commands", refuse("its branch is gone", 409));
  await click("toolbar-retry-all");
  await settle(300);
  const confirm = () => (screen.queryByRole("dialog") ? look(screen.getByRole("dialog")) : null);
  const retry = (name: string) => click(screen.getAllByRole("button", { name }).at(-1)!);
  seen.push(confirm());
  await retry("Retry all");
  await settle(300);
  seen.push([daemon.sent(), confirm(), page.asks()]);
  daemon.on("POST /runs/r1/commands", { run_id: "r2" });
  await retry("Retry");
  await settle(300);
  seen.push([page.asks(), confirm()]);
  await click("toolbar-open-shell");
  seen.push([look("shell"), daemon.sent()]);
  daemon.on("POST /sessions/r1/shell", { session: "pdo-r1-shell" });
  await click("toolbar-open-shell");
  seen.push(look("shell"));
  await click("shell");
  seen.push(look("shell"));
  await page.run(runOf({}, { status: "halted", never_had_a_runner: true }));
  seen.push(toolbar(), await why("toolbar-reopen"));
  await page.run(runOf({}, { status: "failed", no_repo: true }));
  seen.push(toolbar());
  await page.run(runOf({}, { status: "archived" }));
  seen.push(toolbar());
  expect(seen).toEqual([
    [
      "[<pencil> Edit] [<play> Reopen run] [<rotate-ccw> Retry all] [<terminal> Open shell in worktree] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
    ],
    [`POST /runs/r1/commands {"kind":"reopen_run"}`],
    [`POST /runs/r1/commands {"kind":"reopen_run"}`],
    ["<circle-alert> Reopening run failed: the Run is live again‹Reopening run failed: the Run is live again› [<x> Dismiss]‹Dismiss›"],
    ["Retry all nodes?‹Retry all nodes?›", "[100%] [<maximize2> Expand] [<x> Close]", "Archives this run, starts a fresh one", "[Cancel] [Retry all]"],
    [
      [`POST /runs/r1/commands {"kind":"retry_all"}`],
      [
        "Retry all nodes?‹Retry all nodes?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "<circle-x> Retry all failed its branch is gone‹its branch is gone›",
        "Archives this run, starts a fresh one",
        "[Cancel] [Retry]",
      ],
      [],
    ],
    [["open run r2"], null],
    [null, [`POST /runs/r1/commands {"kind":"retry_all"}`, "POST /sessions/r1/shell"]],
    ["[My run in pdo-r1-shell]"],
    null,
    [
      "[<pencil> Edit] [off <play> Reopen run] [<rotate-ccw> Retry all] [<terminal> Open shell in worktree] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] <icon> [<search> Search the Run's transcripts] [<info> Pipeline info]",
    ],
    "Reopen runStopped while it waited for a Runner: nothing of it ever started. Retry it whole instead.",
    [
      "[<pencil> Edit] [<play> Reopen run] [<rotate-ccw> Retry all] [<terminal> Open shell in worktree] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<search> Search the Run's transcripts] [<info> Pipeline info]",
    ],
    ["[<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<search> Search the Run's transcripts] [<info> Pipeline info]"],
  ]);
});

it("greys what the caller may not do on a Run", async () => {
  const page = await openEditor({}, { runs: { r1: { pipeline: rounds(), prompts: {}, run: {} } }, run: runOf({ a: lap(3) }, { status: "awaiting_user", awaiting_reason_code: "region_exhausted", awaiting_region_id: "review" }), before: (d) => ["end_region", "reopen_run", "retry_all"].forEach((verb) => (d.state.denied[`run ${verb} r1`] = `You may not ${verb}.`)) });
  const seen = [await why("loop-region-route-from-manager")];
  await page.run(runOf({}, { status: "completed" }));
  seen.push(await why("toolbar-reopen"), await why("toolbar-retry-all"));
  expect(seen).toEqual(["You may not end_region.", "Reopen runYou may not reopen_run.", "Retry allYou may not retry_all."]);
});

it("leads to the Review of a Run, with what waits there", async () => {
  const comment = (id: string, over: Partial<ReviewComment> = {}): ReviewComment => ({ id, path: "a.rs", side: "new" as never, line: 1, from_ref: "a", to_ref: "b", text: "Why?", excerpt: "", author: "me", sent_at: clock("09:00"), status: "sent", ...over });
  const reply = { author: "a node", text: "Because.", sent_at: clock("09:10") } as never;
  const runs = [[], [comment("1"), comment("2", { status: "resolved" })], [comment("1", { replies: [reply] }), comment("3")], [comment("1", { proposal_pending: true, replies: [reply] })]];
  const page = await live(small(), runOf());
  const seen: unknown[] = [];
  for (const review_comments of runs) {
    await page.run(runOf({}, { review_comments }));
    const link = at("toolbar-review");
    seen.push([link.getAttribute("href"), link.getAttribute("aria-label"), link.textContent, link.querySelector<HTMLElement>(".cv-tb__badge")?.dataset.tone]);
  }
  for (const over of [{ no_repo: true }, { status: "archived" }] as Partial<RunState>[]) {
    await page.run(runOf({}, over));
    seen.push(shown("toolbar-review"));
  }
  expect(seen).toEqual([
    ["/runs/r1/review", "Review", "", undefined],
    ["/runs/r1/review", "Review · 1 pending", "1", "pending"],
    ["/runs/r1/review", "Review · 2 pending, 1 unread reply", "2", "unread"],
    ["/runs/r1/review", "Review · 1 pending, 1 unread reply, 1 resolution proposed", "1", "proposed"],
    false,
    false,
  ]);
});
