/// <reference types="node" />
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { load } from "js-yaml";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEditStore } from "../../pipeline/store/editStore";
import { noteArchived, resetArchivedSinceLoad } from "../../run/store/runsList/archivedSinceLoad";
import { fakeDaemon, settle, Status, type FakeDaemon } from "../../test/daemon";
import { drawnPage, play, showTab, type DrawnPage, type Shot } from "../../test/storyboard";
import { findTour, fullTourMinutes, fullTourSequence } from ".";
import { stepBody } from "../tour";
import { OVERVIEW_TOUR as TOUR } from "./overview";
import { exampleTriggerId, overviewRunId } from "./overviewPreparation";
import { IMPLEMENTER_SCRIPT, OVERVIEW_PIPELINE_YAML, REVIEWER_SCRIPT } from "./overviewPipeline";

const MY_RUN = "tour-overview-k3x9";
const MY_TRIGGER = "tutorial-example-trigger-k3x9";
type Run = { run_id: string; name: string; status: string; pipeline_name: string; triggered_by?: string; failure_reason?: string; awaiting_reason?: string };
type Trigger = { id: string; name: string; enabled: boolean; guard_command?: string };
type Told<T> = { body: T; path: string };
const run = (run_id: string, more: Partial<Run> = {}): Run => ({ run_id, name: MY_RUN, status: "completed", pipeline_name: "tutorial-overview", ...more });
const trigger = (id: string, more: Partial<Trigger> = {}): Trigger => ({ id, name: MY_TRIGGER, enabled: true, guard_command: "false", ...more });

/** A daemon that keeps what it is told. A Run it launches ends as `ends` says, after two readings. */
function instance({ runs = [], triggers = [], pipelines = [], ends = {} }: { runs?: Run[]; triggers?: Trigger[]; pipelines?: { id: string }[]; ends?: Partial<Run> } = {}) {
  const readings: Record<string, number> = {};
  return fakeDaemon({
    "POST /repos/create": { path: "/tmp/pdo-tutorial", created: true },
    "GET /pipelines": () => [...pipelines],
    "POST /pipelines": ({ body }: Told<{ name: string }>) => (pipelines.push({ id: body.name }), { id: body.name }),
    "PUT /pipelines/*": { ok: true },
    "GET /runs": () => runs,
    "POST /runs": ({ body }: Told<{ name: string }>) => (runs.unshift(run("new", { name: body.name, status: "running" })), { run_id: "new" }),
    "GET /runs/*": ({ path }: { path: string }) => {
      const read = runs.find((r) => path === `/runs/${r.run_id}`)!;
      readings[path] = (readings[path] ?? 0) + 1;
      if (read.status === "running" && readings[path] > 2) Object.assign(read, { status: "completed" }, ends);
      return read;
    },
    "GET /triggers": () => triggers,
    "POST /triggers": ({ body }: Told<{ name: string }>) => (triggers.push(trigger("new", body)), { id: "new" }),
    "PATCH /triggers/*": {},
    "DELETE /triggers/*": {},
  });
}
const step = (id: string) => TOUR.intro!.prepare.find((item) => item.id === id)!;
const prepare = async () => {
  const all = Promise.all(TOUR.intro!.prepare.map((item) => item.run()));
  await settle(5_000);
  await all;
};
const edit = () => useEditStore.getState();
const writes = (daemon: FakeDaemon) => daemon.asked(/^(?!GET)/);

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("pdo.tour.identity", "k3x9");
});
afterEach(() => {
  useEditStore.setState({ openTabs: [], activeTabId: null, pipelines: [], selection: { kind: "none", id: null } });
  resetArchivedSinceLoad();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("Overview", () => {
  let page: DrawnPage;
  let shown: string;
  const all = (...what: (string | (() => void))[]) => () => what.forEach((w) => (typeof w === "string" ? page.change(w) : w()));
  /** The left panel shows another tab, with its list. */
  const LISTS: Record<string, string> = {
    runs: "+runs-list>new-run-button +runs-list>[data-run-row=other]>run-select-control +runs-list>[data-run-row=mine]>run-select-control",
    triggers: "+triggers-list-panel>[data-trigger-row=t1]",
    library: "+library-list>new-pipeline-button +library-list>library-row-tutorial-overview",
  };
  const tab = (name: string) => () => {
    if (shown) page.change(`-left-tab-${shown} +left-tab-${shown} -${LISTS[shown].slice(1).split(">")[0]}`);
    page.change(`${shown ? `-left-tab-${name} ` : ""}+left-tab-${name}[aria-selected=true] ${LISTS[name]}`);
    shown = name;
  };
  const open = (id: string, pipeline = load(OVERVIEW_PIPELINE_YAML) as object) => () => showTab(id, `run-${id}`, pipeline);
  const select = (id: string) => () => useEditStore.setState({ selection: { kind: "node", id } });
  const selectEdge = (edgeIndex: number) => () => useEditStore.setState({ selection: { kind: "edge", id: null, edgeIndex } });
  const RUN_PANE = "+inspector-pane-run>port-row[data-kind=input][data-port=task] +inspector-pane-run>port-row[data-kind=output][data-port=code] +inspector-pane-run>term-restore";
  const INSPECTOR = `+inspector-tab-run +inspector-tab-config ${RUN_PANE}`;
  const archived = all(() => {
    noteArchived("mine");
    page.runs = page.runs.filter((r) => r.run_id !== "mine");
  }, "-[data-run-row=mine] +runs-list>run-archived-section");

  beforeEach(async () => {
    instance({ runs: [run("mine")], triggers: [trigger("t1")] });
    await prepare();
    shown = "";
    page = drawnPage("+#left[data-panel] +#center[data-panel] +#right[data-panel] +left-tab-triggers +left-tab-library +open-settings +open-stats");
    page.runs = [run("other", { name: "tour-overview-zzzz", status: "running" }), run("mine")];
    tab("runs")();
  });

  it("shows a reader around, who looks behind every door", () => {
    const { more } = play(TOUR, page, [
      ["", "intro"],
      ["Start", "open-run: Click `tour-overview-k3x9` in the list. | [data-run-row=mine] |"],
      [tab("library"), "open-run: Click Runs, then `tour-overview-k3x9` in the list. | left-tab-runs |"],
      [tab("runs"), "open-run: Click `tour-overview-k3x9` in the list. | [data-run-row=mine] |"],
      [open("other"), "same"],
      [open("mine"), "canvas: A pipeline is a succession of nodes linked by edges, drawn here. | around #center[data-panel] | Next · Previous"],
      ["Previous", "open-run: `tour-overview-k3x9` is open. | [data-run-row=mine] | Next"],
      ["Next", "canvas: A pipeline is a succession of nodes linked by edges, drawn here. | around #center[data-panel] | Next · Previous"],
      ["Next", "left-panel: Your Runs live here, newest first, next to the Triggers and the Pipelines tabs. | #left[data-panel] | ="],
      ["Next", "right-panel: The details of whatever is selected: a node, an edge. | #right[data-panel] | ="],
      ["Next", "open-implementer: Click the implementer card. | node implementer | Previous"],
      [all(select("reviewer"), INSPECTOR), "same"],
      [select("implementer"), "open-implementer: A node is usually an agent running in a harness (Claude Code, Copilot, …); here it is a script, so the tour costs nothing. | node implementer, see #right[data-panel], note on port-row[data-kind=input][data-port=task]: Its input, task: what the edge from Start delivered — the Run's prompt., note on inspector-tab-config: Config: the node's prompt and skills, read-only. | Next · Previous"],
      ["-inspector-pane-run +inspector-pane-edit", "= | node implementer, see #right[data-panel], note on inspector-tab-config: Config: the node's prompt and skills, read-only. | ="],
      ["Next", "outputs: Click the Run tab: a finished node's outputs are listed there. | inspector-tab-run, see #right[data-panel] | Previous"],
      [`-inspector-pane-edit ${RUN_PANE}`, "outputs: A finished node's outputs are listed here: implementer wrote one, code. | port-row[data-kind=output][data-port=code], see #right[data-panel] | ="],
      ["+artifact-modal[data-port=code]", "outputs: This is code, the file implementer wrote — and exactly what reviewer received through their edge. | around artifact-modal[data-port=code] | Next · Previous"],
      ["Next", "output-viewer: Outputs open in this viewer, markdown rendered; a looped node's iterations page through here too. | = | Previous"],
      ["Previous", "outputs: This is code, the file implementer wrote — and exactly what reviewer received through their edge. | = | Next · Previous"],
      ["Next", "output-viewer: Outputs open in this viewer, markdown rendered; a looped node's iterations page through here too. | = | Previous"],
      ["-artifact-modal", "terminal: Click the ended session bar to unfold its terminal. | term-restore, see #right[data-panel] |"],
      ["-inspector-pane-run +inspector-pane-edit", "terminal: Click the Run tab: every node runs in its own terminal, and it is shown there. | inspector-tab-run, see #right[data-panel] |"],
      [`-inspector-pane-edit ${RUN_PANE}`, "terminal: Click the ended session bar to unfold its terminal. | term-restore, see #right[data-panel] |"],
      ["60s", "same"],
      ["-term-restore +inspector-pane-run>tmux-terminal", "terminal: Every node runs in its own terminal; this one is frozen on the lines the script printed. | tmux-terminal, see #right[data-panel] | Next"],
      ["+terminal-fullsize", "= | tmux-terminal | ="],
      ["-terminal-fullsize", "= | tmux-terminal, see #right[data-panel] | ="],
      ["Next", "open-end-edge: Click the edge from reviewer down to End. | edge reviewer(review)→End | Previous"],
      ["+edge-condition-label-e-3", "= | edge reviewer(review)→End, edge-condition-label-e-3 | ="],
      [all("-inspector-pane-run -inspector-tab-run -inspector-tab-config +edge-detail-panel>condition-row", selectEdge(2)), "= | = |"],
      [selectEdge(3), "open-end-edge: An edge carries conditions on its source's outputs and fires when the source finishes. | edge reviewer(review)→End, edge-condition-label-e-3, see #right[data-panel], note on condition-row: The condition: this edge fires only when reviewer's review says verdict = pass. | Next"],
      ["Next", "open-start: Click Start at the top to see the prompt this Run was started with. | node Start | Previous"],
      [all("-edge-detail-panel", select("start")), "open-start: Start and End are special nodes: Start holds the prompt this Run was started with, shown on the right, and End is where a Run stops. | = | ="],
      ["+start-inspector>start-input-text", "= | node Start, see #right[data-panel], note on start-input-text: The input this Run was started with — the prompt typed in New Run. | Next · Previous"],
      ["Next", "runs-tab: Sort and filter your Runs here, and start a new one with New Run. | left-tab-runs[aria-selected=true], new-run-button | ="],
      ["Previous", "open-start: Start and End are special nodes: Start holds the prompt this Run was started with, shown on the right, and End is where a Run stops. | node Start, see #right[data-panel], note on start-input-text: The input this Run was started with — the prompt typed in New Run. | ="],
      ["Previous", "open-end-edge: Click the edge from reviewer down to End. | edge reviewer(review)→End, edge-condition-label-e-3 |"],
      [all("-start-inspector +edge-detail-panel>condition-row", selectEdge(3)), "open-end-edge: An edge carries conditions on its source's outputs and fires when the source finishes. | edge reviewer(review)→End, edge-condition-label-e-3, see #right[data-panel], note on condition-row: The condition: this edge fires only when reviewer's review says verdict = pass. | Next"],
      ["Next", "open-start: Click Start at the top to see the prompt this Run was started with. | node Start | Previous"],
      [all("-edge-detail-panel +start-inspector>start-input-text", select("start")), "open-start: Start and End are special nodes: Start holds the prompt this Run was started with, shown on the right, and End is where a Run stops. | node Start, see #right[data-panel], note on start-input-text: The input this Run was started with — the prompt typed in New Run. | Next · Previous"],
      [tab("triggers"), "same"],
      ["Next", "runs-tab: Click Runs. | left-tab-runs | Previous"],
      [tab("runs"), "runs-tab: Sort and filter your Runs here, and start a new one with New Run. | left-tab-runs[aria-selected=true], new-run-button | Next · Previous"],
      ["Next", "status-icon: Its shape tells you where the Run is: a check means finished, a turning circle means running, a question mark means it waits for you. | [data-run-row=mine]>run-select-control | Previous · Skip"],
      ["+runs-list>[data-run-row=other]>run-select-control[hovered]", "same"],
      ["+runs-list>[data-run-row=mine]>run-select-control[hovered]", "worktree: A Run works in its own git worktree of the repository, which stays on disk until you clean it up. | [data-run-row=mine] | Next · Previous"],
      ["Next", "archive-run: Open the ⋯ menu of your Run's row, choose Cleanup, then confirm. | = | Previous · Skip"],
      ["+run-menu-cleanup[data-run-id=other]", "same"],
      ["-run-menu-cleanup +run-menu-cleanup[data-run-id=mine]", "archive-run: Choose Cleanup, then confirm. | around run-menu-cleanup[data-run-id=mine] | ="],
      ["-run-menu-cleanup +cleanup-confirm-modal", "archive-run: Cleanup removes the Run's worktree and keeps its history and outputs. | cleanup-confirm-modal | ="],
      [() => noteArchived("other"), "same"],
      [all("-cleanup-confirm-modal", archived), "archive-run: Archived: the worktree is gone and the Run moved to the Archived section. | run-archived-section | Next · Skip"],
      ["+runs-list>[data-run-row=mine]", "= | [data-run-row=mine] | Next · Previous · Skip"],
      ["Next", "triggers-tab: Click Triggers. | left-tab-triggers | Previous"],
      [tab("triggers"), "triggers-tab: This is `tutorial-example-trigger-k3x9`, set up for the tour: every 15 minutes it would launch tutorial-overview, but its guard always says no. | [data-trigger-row=t1] | Next · Previous, off screen"],
      ["Next", "pipelines-tab: Click Pipelines. | left-tab-library | Previous"],
      [tab("library"), "pipelines-tab: Pipelines are declared and edited here; tutorial-overview is the one you just toured. | library-row-tutorial-overview | Next · Previous"],
      ["Next", "settings-button: Harnesses, agent profiles, skills and these tutorials live behind this button. | open-settings | ="],
      ["Next", "stats-button: What your Runs cost and how long they took, by pipeline, node and model. | open-stats | ="],
      ["Next", "finished: Canvas, nodes linked by edges, listed and detailed around it; Edges, conditions on outputs, like `verdict = pass`; Run, archived, its outputs stay; Trigger, the example one is gone"],
    ], { sentences: 4, never: /\b(green|orange|blue|red|grey|colou?r|dots?)\b|archive icon/i });
    expect(more).toMatchObject({ outputs: ["Click code to read it."], "status-icon": ["Hover it for details."] });
  });

  const EDITED = { nodes: [{ id: "s", type: "start" }, { id: "a", name: "coder", type: "agent" }, { id: "b", name: "checker", type: "agent" }, { id: "e", type: "end" }], edges: [{ source: { node: "b", port: "out" }, target: { node: "e", port: "in" } }] };
  it.each<[string, string, () => () => void, Shot[]]>([
    ["the Runs list is filtered", "worktree", () => all("-[data-run-row=mine]"), [["", "worktree: A Run works in its own git worktree of the repository, which stays on disk until you clean it up. | nothing | Next"],
      ["16s", "stopped on worktree: waited for your Run in the list |"]]],
    ["the archive is skipped", "archive-run", () => all(), [["", "archive-run: Open the ⋯ menu of your Run's row, choose Cleanup, then confirm. | [data-run-row=mine] | Previous · Skip"],
      ["Skip", "triggers-tab: Click Triggers. | left-tab-triggers | Previous"]]],
    ["the Run was kept", "stats-button", () => all(), [["", "stats-button: What your Runs cost and how long they took, by pipeline, node and model. | open-stats | Next · Previous"],
      ["Next", "finished: Canvas, nodes linked by edges, listed and detailed around it; Edges, conditions on outputs, like `verdict = pass`; Run, still in your list, with its worktree; Trigger, the example one is gone"]]],
    ["the list still holds the archived Run", "archive-run", () => all(), [["", "archive-run: Open the ⋯ menu of your Run's row, choose Cleanup, then confirm. | [data-run-row=mine] | Previous · Skip"],
      [() => (page.runs = [run("mine", { status: "archived" })]), "archive-run: Archived: the worktree is gone and the Run moved to the Archived section. | = | Next · Previous · Skip"]]],
    ["the Trigger's row is not there yet", "triggers-tab", () => all(), [["", "triggers-tab: Click Triggers. | left-tab-triggers | Previous"],
      [all(tab("triggers"), "-[data-trigger-row=t1]"), "triggers-tab: This is `tutorial-example-trigger-k3x9`, set up for the tour: every 15 minutes it would launch tutorial-overview, but its guard always says no. | triggers-list-panel | Next"]]],
    ["the reader's own tutorial-overview: its first agent", "open-implementer", () => open("mine", EDITED), [["", "open-implementer: Click the implementer card. | node coder | Previous"]]],
    ["the reader's own tutorial-overview: its last edge", "open-end-edge", () => open("mine", EDITED), [["", "open-end-edge: Click the edge from reviewer down to End. | edge checker(out)→e |"]]],
  ])("%s", (_, from, before, shots) => {
    before()();
    play(TOUR, page, shots, { from, sentences: 4 });
  });

  it("names the tours that go further, and what an empty right panel shows", () => {
    page.change("+inspector-pane-run>tmux-terminal");
    const told = (id: string) => stepBody(TOUR.steps.find((s) => s.id === id)!, page.see(null));
    expect(told("right-panel")).toContain("With nothing selected it shows Pipeline info");
    expect([told("runs-tab"), told("terminal")].map((body) => /First run( tour fills that form with you| shows you how)\.$/.test(body))).toEqual([true, true]);
    tab("library")();
    expect(told("pipelines-tab")).toMatch(/The First pipeline tour builds one with you\.$/);
  });

  it("draws the status icons by their shape, and leaves the inspector's navigation live", () => {
    const explore = Object.fromEntries(TOUR.steps.flatMap((s) => (s.explore ? [[s.id, s.explore]] : [])));
    const navigation = [
      '[data-testid="inspector-tab-run"]', '[data-testid="inspector-tab-config"]', '[data-testid^="detail-tab-"]', ".ri .d-sec__toggle",
      '[data-testid="term-restore"]', '[data-testid="term-expand"]', '[data-testid="term-copy"]',
    ];
    expect(explore).toEqual({ "open-implementer": navigation, outputs: navigation, terminal: navigation });
    const icon = TOUR.steps.find((s) => s.id === "status-icon")!;
    // What a step without a button waits for.
    expect(TOUR.steps.flatMap((step) => (step.advanceHint ? [`${step.id} ${step.advanceHint}`] : []))).toEqual([
      "open-run advances when the Run opens", "open-implementer advances when the inspector shows the node", "outputs advances when the output opens", "output-viewer advances when the viewer closes",
      "terminal advances when the terminal opens", "open-end-edge advances when the edge is selected", "open-start advances when Start is selected", "runs-tab advances when the tab opens",
      "status-icon Hover the status icon of your Run", "archive-run advances once the Run is archived", "triggers-tab advances when the tab opens", "pipelines-tab advances when the tab opens",
    ]);
    expect(icon.illustration!.rows.map((row) => `${row.status}, ${row.label}`)).toEqual([
      "completed, a check: finished", "running, a turning circle: running", "awaiting_user, a question mark: waits for you", "failed, a cross: failed",
    ]);
  });
});

describe("Overview prepares", () => {
  it("everything once, in order, waits for the Run to end, and finds it all again", async () => {
    const daemon = instance();
    let ready = false;
    const all = Promise.all(TOUR.intro!.prepare.map((item) => item.run())).then(() => (ready = true));
    await settle(1_500);
    expect(ready).toBe(false); // the Run is not over
    await settle(1_000);
    await all;
    const [repo, created, saved, launched, installed, ...more] = writes(daemon);
    expect([repo.slice(0, 50), created, saved, JSON.parse(launched.slice(11)), JSON.parse(installed.slice(15)), more]).toEqual([
      'POST /repos/create {"parent":"/tmp","name":"pdo-tu',
      'POST /pipelines {"name":"tutorial-overview"}',
      `PUT /pipelines/tutorial-overview ${JSON.stringify({ yaml: OVERVIEW_PIPELINE_YAML, prompts: { implementer: IMPLEMENTER_SCRIPT, reviewer: REVIEWER_SCRIPT } })}`,
      {
        pipeline: "tutorial-overview", pipeline_id: "tutorial-overview", name: MY_RUN, auto_name: false, target_repo: "/tmp/pdo-tutorial", variables: {}, sandbox: "off",
        input: "Show me around PDO: implement a tiny change, then review it and hand back a verdict.",
      },
      {
        name: MY_TRIGGER, auto_name: false, pipeline_id: "tutorial-overview", target_repo: "/tmp/pdo-tutorial", cron: "*/15 * * * *", guard_command: "false", overlap_policy: "skip",
        input_template: "An example input. This Trigger's guard refuses every fire, so it never starts a Run.",
      },
      [],
    ]);
    const found = () => [overviewRunId(), exampleTriggerId(), edit().pipelines.map((p) => p.id)];
    expect(found()).toEqual(["new", "new", ["tutorial-overview"]]); // the Library list was read again
    expect(TOUR.intro!.prepare.map((item) => item.ready)).toEqual([
      "Training repository /tmp/pdo-tutorial ready", "Pipeline tutorial-overview in the Library",
      `Example Trigger ${MY_TRIGGER} active (it never fires a Run)`, `Run ${MY_RUN} completed`,
    ]);

    expect(TOUR.intro!.prepare.map((item) => item.pending)).toEqual([
      "Training repository /tmp/pdo-tutorial…", "Pipeline tutorial-overview in the Library…", `Example Trigger ${MY_TRIGGER}…`, `Run ${MY_RUN} running…`,
    ]);

    expect(TOUR.intro!.prepare.map((item) => item.failureTitle)).toEqual(["The training repository could not be created", "The tour's pipeline could not be created", "The example Trigger could not be created", "The tour's Run did not complete"]);

    await prepare();
    expect([writes(daemon).slice(5), found()]).toEqual([[repo], ["new", "new", ["tutorial-overview"]]]);
    expect(daemon.unknown).toEqual([]);

    // Another tab just created the pipeline; the daemon refuses, and says why.
    const other = instance();
    other.on("POST /pipelines", new Status(409, { error: "already exists" }));
    await step("pipeline").run();
    expect(writes(other)).toHaveLength(1);
    other.on("POST /repos/create", new Status(400, { error: "/tmp is read-only" }));
    await expect(step("repo").run()).rejects.toThrow("/tmp is read-only");
  });

  it("a completed Run of this browser, the newest, or a new one", async () => {
    const visits = async (options: Parameters<typeof instance>[0], identity = "k3x9", launch?: Status) => {
      localStorage.setItem("pdo.tour.identity", identity);
      const daemon = instance(options);
      if (launch) daemon.on("POST /runs", launch);
      const visited = step("run").run().then(overviewRunId, (e: Error) => `${e.message}${overviewRunId() ?? ""}`);
      await settle(200_000);
      return [await visited, daemon.asked(/^POST .runs /).length];
    };
    const running = { status: "running" };
    const seen = {
      "behind a neighbour's": await visits({ runs: [run("theirs", { name: "tour-overview-zzzz" }), run("mine")] }),
      "the newest": await visits({ runs: [run("a"), run("b")] }),
      "over, rather than still running": await visits({ runs: [run("busy", running), run("over")] }),
      "still running, so waited for": await visits({ runs: [run("busy", running)] }),
      "none is mine to take": await visits({
        runs: [run("gone", { status: "archived" }), run("else", { pipeline_name: "mine" }), run("fired", { triggered_by: "t1" }), run("old", { name: "tour-overview" }), run("bad", { status: "failed" })],
      }),
      "another browser": await visits({ runs: [run("mine")] }, "zzzz"),
      failed: await visits({ ends: { status: "failed", failure_reason: "reviewer wrote no review" } }),
      waiting: await visits({ ends: { status: "awaiting_user", awaiting_reason: "no sandbox" } }),
      stopped: await visits({ ends: { status: "stopped" } }),
      endless: await visits({ ends: running }),
      refused: await visits({}, "k3x9", new Status(400, { error: "script node has an empty body" })),
    };
    expect(seen).toEqual({
      "behind a neighbour's": ["mine", 0],
      "the newest": ["a", 0],
      "over, rather than still running": ["over", 0],
      "still running, so waited for": ["busy", 0],
      "none is mine to take": ["new", 1],
      "another browser": ["new", 1],
      failed: [`Run ${MY_RUN} ended \`failed\` instead of \`completed\`: reviewer wrote no review`, 1],
      waiting: [`Run ${MY_RUN} ended \`awaiting_user\` instead of \`completed\`: no sandbox`, 1],
      stopped: [`Run ${MY_RUN} ended \`stopped\` instead of \`completed\`.`, 1],
      endless: [`Run ${MY_RUN} was still running after 3 minutes.`, 1],
      refused: ["script node has an empty body", 1],
    });
  });

  it("no longer reads the Run once the card is closed", async () => {
    const daemon = instance({ runs: [run("busy", { status: "running" })], ends: { status: "running" } });
    const closed = new AbortController();
    const told = step("run").run(closed.signal).catch((e: Error) => e.message);
    await settle(1_500);
    closed.abort();
    expect(await told).toBe("The tour was closed.");
    expect(vi.getTimerCount()).toBe(0);
    const read = daemon.asked().length;
    await settle(5_000);
    expect([read, daemon.asked().length]).toEqual([3, 3]);

    // Closed before it had looked: nothing is launched, and nothing is waited for.
    const late = async (runs: Run[]) => {
      const daemon = instance({ runs });
      const told = await step("run").run(closed.signal).catch((e: Error) => e.message);
      return [told, daemon.asked(/^\S+ .runs/)];
    };
    expect([await late([run("busy", { status: "running" })]), await late([])]).toEqual([["The tour was closed.", ["GET /runs"]], ["The tour was closed.", ["GET /runs"]]]);
  });

  it("an example Trigger of this browser, harmless, and removes it at the end", async () => {
    const left = async (...triggers: Trigger[]) => {
      const daemon = instance({ triggers });
      await step("trigger").run();
      return [exampleTriggerId(), daemon.asked(/^(POST|PATCH) .triggers/).map((line) => line.replace(/,"pipeline_id.*/, "…"))];
    };
    const others = [trigger("theirs", { name: "tutorial-example-trigger-zzzz" }), trigger("old", { name: "tutorial-example-trigger" })];
    expect([await left(trigger("mine")), await left(trigger("paused", { enabled: false })), await left(trigger("edited", { guard_command: "true" })), await left(trigger("bare", { guard_command: undefined })), await left(...others)]).toEqual([
      ["mine", []],
      ["paused", ['PATCH /triggers/paused {"enabled":true,"guard_command":"false"}']],
      ["edited", ['PATCH /triggers/edited {"enabled":true,"guard_command":"false"}']],
      ["bare", ['PATCH /triggers/bare {"enabled":true,"guard_command":"false"}']],
      ["new", [`POST /triggers {"name":"${MY_TRIGGER}"…`]],
    ]);

    const daemon = instance({ triggers: [trigger("mine"), trigger("nightly", { name: "nightly" }), trigger("twice"), ...others] });
    daemon.on("DELETE /triggers/twice", new Status(404));
    const [{ failureTitle, run: tidyUp }, ...more] = TOUR.teardown!;
    await tidyUp();
    // The one without a suffix is from before the browsers had an identity.
    expect([writes(daemon), exampleTriggerId(), failureTitle, more]).toEqual([
      ["DELETE /triggers/mine", "DELETE /triggers/twice", "DELETE /triggers/old"], null, `The example Trigger ${MY_TRIGGER} could not be removed`, [],
    ]);
  });
});

it("the full tour starts with the Overview, which needs no agent", () => {
  expect([fullTourSequence().map((tour) => tour.id), fullTourMinutes(), findTour("overview"), findTour("gone")]).toEqual([["overview", "first-run", "first-pipeline"], 16, TOUR, null]);
});

describe("tutorial-overview", () => {
  type Doc = { nodes: { id: string; type: string; view: object }[]; edges: Record<string, unknown>[] };
  it("is implement-review with two scripts, wired on the verdict", () => {
    const ours = load(OVERVIEW_PIPELINE_YAML) as Doc;
    const model = load(readFileSync(resolve(import.meta.dirname, "../../../../scripts/readme-media/fixture/targets/implement-review.yaml"), "utf-8")) as Doc;
    const layout = ({ nodes, edges }: Doc) => [nodes.map(({ id, view }) => [id, view]), edges.map((e) => [e.source_anchor, e.waypoints, e.target_anchor, e.condition_label_pos])];
    expect(layout(ours)).toEqual(layout(model));
    expect([ours.nodes.map((n) => n.type), ours.edges.map((e) => e.when), OVERVIEW_PIPELINE_YAML.includes("image_list")]).toEqual([
      ["start", "end", "script", "script"], [undefined, undefined, { verdict: { eq: "fail" } }, { verdict: { eq: "pass" } }], false,
    ]);
  });

  it.each([["implementer", IMPLEMENTER_SCRIPT, "CODE", /^# What the implementer did\n/], ["reviewer", REVIEWER_SCRIPT, "REVIEW", /^---\nverdict: pass\n---\n[^]*```mermaid\nflowchart/]])("%s writes its output, hands it over, and leaves with its pane", (name, script, output, written) => {
    const dir = mkdtempSync(join(tmpdir(), "overview-"));
    try {
      const [bin, repo] = ["bin", "repo"].map((d) => (mkdirSync(join(dir, d)), join(dir, d)));
      const stub = (command: string, body: string) => writeFileSync(join(bin, command), `#!/bin/sh\n${body}\n`, { mode: 0o755 });
      const log = join(dir, "log");
      stub("sleep", `echo "sleep $1" >> ${log}`);
      stub("git", `echo git >> ${log}`);
      stub("pdo", `echo "pdo $1, $(test -s ${dir}/out && echo written)" >> ${log}`);
      stub("tmux", `echo tmux >> ${log}; test $(grep -c tmux ${log}) -lt 3`); // the pane is reaped at the third look
      const printed = execFileSync("bash", ["-c", script], { cwd: repo, encoding: "utf-8", env: { PATH: `${bin}:/usr/bin:/bin`, [`PDO_OUTPUT_${output}`]: join(dir, "out") } });
      expect(printed.trim().split("\n").every((line) => line.startsWith(`${name}: `) && line.length < 50)).toBe(true);
      expect(readFileSync(join(dir, "out"), "utf-8")).toMatch(written);
      expect(readFileSync(log, "utf-8").trim().split("\n")).toEqual(["sleep 1", "pdo complete, written", "tmux", "sleep 0.2", "tmux", "sleep 0.2", "tmux"]);
      expect(readdirSync(repo)).toEqual([]);
    } finally {
      rmSync(dir, { recursive: true });
    }
  });
});
