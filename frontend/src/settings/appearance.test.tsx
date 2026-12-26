import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetAppearance } from "../hooks/useAppearance";
import { resetRunCosts } from "../run/store/runCosts";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { TriggerListEntry } from "../shared/generated/TriggerListEntry";
import Toaster from "../shared/ui/Toaster";
import { DEFAULT_UI_SCALE, setUiScale } from "../lib/uiScale";
import { useEditStore } from "../pipeline/store/editStore";
import { useWiringStore } from "../stores/wiringStore";
import type { SettingsDaemon } from "../test/settingsDaemon";
import { flip, row, section, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look as lookAt, settle, shown } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";
import AppearanceCategory from "./components/settingsSurface/AppearanceCategory";
import { findCategory } from "./model/settingsCategories";

/**
 * Settings › Appearance: what each person sees of the lists, the canvas and the panels,
 * kept for their account as deviations from the defaults (ADR-0111), with previews made
 * of the very rows and cards of the product.
 */

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
  resetAppearance();
  resetRunCosts();
  setBundleLoader(async () => ({ Mark: () => <i data-testid="mark">mark</i> }));
});
afterEach(async () => {
  await stopSettings();
  resetAppearance();
  setUiScale(DEFAULT_UI_SCALE);
  useWiringStore.setState(useWiringStore.getInitialState());
  useEditStore.setState({ pipelines: [], singleTabMode: false });
});

const run = (run_id: string, hour: string, over: Partial<RunListEntry> = {}) =>
  ({ run_id, name: run_id, pipeline_name: "implement", status: "completed", stalled: false, started_at: `2026-01-01T${hour}:00Z`, completed_at: `2026-01-01T${hour}:30Z`, effective_repo: "/r", ...over }) as RunListEntry;
const RUNS = [
  run("parent", "12:00", { triggered_by: "nightly", provenance: { label: "Demo", link: "#/x", extension: "demo" }, nodes: [{ id: "a", status: "completed" }, { id: "b", status: "running" }] } as object),
  run("child", "12:10", { parent_run_id: "parent" }),
  run("older", "09:00"),
];
const TRIGGERS = [
  { id: "t1", name: "Nightly", pipeline_id: "p", pipeline_name: "implement", cron: "0 3 * * *", guard_command: "true", overlap_policy: "skip", enabled: true, next_fire_at: "2026-01-03T03:00:00Z", last_fired_at: "2026-01-02T03:00:00Z", last_outcome: "fired", variables: {} },
  { id: "t2", name: "Weekly", pipeline_id: "p", pipeline_name: "review", cron: "0 3 * * 1", overlap_policy: "skip", enabled: false, next_fire_at: null, last_fired_at: null, last_outcome: null, variables: {} },
] as unknown as TriggerListEntry[];
const PIPELINES = [
  { id: "p1", name: "implement", scope: "instance", path: "", node_count: 3, modified: "2026-01-01T09:00:00Z", variables: {}, prompt_required: false, validation: { kind: "all" }, draft: null, version: { number: 4, title: "" } },
  { id: "p2", name: "review", scope: "instance", path: "", node_count: 3, modified: "2025-12-31T09:00:00Z", variables: {}, prompt_required: false, validation: { kind: "none" }, draft: { changes: 1, nodes: 3, participants: [] } },
] as unknown as PipelineListEntry[];

/** The Run behind the canvas and Info previews: a fork, then an orchestrator with children. */
function serveRun() {
  const ran = (status: string, minutes: number, usd: number) => ({ status, iter: 1, iterations: [{}], started_at: "2026-01-01T12:00:00Z", completed_at: `2026-01-01T12:${String(minutes).padStart(2, "0")}:00Z`, cost: { usd, form: "reported", reported_in_usd: true, partial: false, executions: 1, readable_executions: 1 } });
  const node = (id: string, y: number, over: object = {}) => ({ id, name: id, type: "agent", interactive: false, inputs: [], outputs: [{ name: "out" }], view: { x: 0, y }, ...over });
  daemon.on("GET /runs/parent", {
    run_id: "parent", name: "parent", status: "failed", failure_reason: "node `merge` exited 1", pipeline_name: "implement", input: null, harness: "claude", sandbox: "full", target_repo: "/code/shop", runner: "gpu-1", triggered_by: "nightly", provenance: { label: "Demo", link: "#/x", extension: "demo" }, started_at: "2026-01-01T12:00:00Z", completed_at: "2026-01-01T12:14:00Z", sessions_spawned: 5,
    nodes: { plan: ran("completed", 3, 0.31), tdd: ran("completed", 7, 1.24), docs: { ...ran("completed", 2, 0.18), isolated_worktree: true }, dispatch: ran("completed", 4, 0.68), merge: ran("failed", 1, 0.05) },
    edges: [], node_defs: [{ id: "dispatch", orchestrator: true }], loop_states: {}, foreach_states: {}, collection_states: {}, switch_states: {},
  });
  daemon.on("GET /runs/parent/pipeline", { pipeline: { name: "implement", version: "1.0", variables: {}, nodes: [node("start", 0, { type: "start" }), node("plan", 100), node("tdd", 200), node("docs", 200, { agent_choice: { mode: "profile", profile_id: "default" } }), node("dispatch", 300, { orchestrator: true }), node("merge", 400)], edges: [] } });
  daemon.on("GET /runs/costs", { runs: [{ run_id: "parent", cost: { usd: 2.41, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [] } }] });
  daemon.on("GET /runs/parent/source-drift", { state: "available", source_branch: "main", fork: "c2f81a0", ahead: 3, behind: 1 });
  daemon.on("GET /runs/parent/children", { run_id: "parent", nodes: [{ node_id: "dispatch", children: [{ run_id: "c1", status: "running" }, { run_id: "c2", status: "completed" }] }] });
}
/** An extension that adds a mark everywhere the lists and the canvas take one, one hidden by default. */
function serveMarks() {
  const mark = (location: string, id: string, over: object = {}) => ({ location, id, label: `Mark ${id}`, type: location === "run/info" ? "section" : "decoration", component: "Mark", ...over });
  daemon.on("GET /ext", [
    {
      id: "demo", name: "Demo", version: "1.0.0",
      ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [mark("run/item", "run"), mark("run/item/people", "people", { hidden_by_default: true }), mark("trigger/item", "trigger"), mark("pipeline/item", "pipeline"), mark("marker/item", "marker"), mark("run/info", "info")] },
    },
  ]);
}

async function open(over: object = {}) {
  const view = render(
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
      <AppearanceCategory sections={findCategory("appearance").sections} {...over} />
      <Toaster />
    </ExtensionContextProvider>,
  );
  await settle(10);
  return view;
}
const BLOCKS = ["runs-list", "run-canvas", "run-info", "node-panel", "chat-mode", "triggers-list", "pipelines-list"];
/** The previews are inert: seen, not used. */
const look = (target: string | Element) => lookAt(target, { inert: true });
const preview = (block: string) => look(`appearance-preview-${block}`);
/** The last document kept for the account. */
const kept = () => JSON.parse(daemon.sent(/PUT \/actors\/me\/appearance/).at(-1)?.replace(/^\S+ \S+ /, "") ?? "null");
const switches = () => [...document.querySelectorAll<HTMLElement>(".set-ablock__point > .set-row")].map((r) => r.dataset.testid!.replace("setting-row-", ""));
/** The elements the previews ring because they are pointed at, `ghost` for one that is hidden, and how many times. */
const rung = () => {
  const names = [...document.querySelectorAll<HTMLElement>("[data-pointed]")].map((el) => `${el.dataset.element}${el.dataset.ghost ? " ghost" : ""}`);
  return [...new Set(names)].map((name) => `${name} x${names.filter((n) => n === name).length}`).join(", ");
};

describe("the page", () => {
  it("opens on the defaults, over samples while there is nothing to show", async () => {
    await open();
    expect(section("theme")).toEqual([
      "Theme",
      "Theme‹Theme›",
      "[on Acogni]‹Acogni› [Classic]‹Classic›",
      "<user-round: Your account, saved at once>‹Your account, saved at once›",
      "Dark mode‹Dark mode›",
      "[on Dark mode]‹Dark mode›",
      "<user-round: Your account, saved at once>‹Your account, saved at once›",
      "Colour-blind friendly status colours‹Swaps the status colours for a set that stays apart under red-green colour blindness (deuteranopia, protanopia): completed, failed and awaiting no longer look alike. Status shapes do not change. Applies to every Theme, light and dark, on every device you sign in from.›",
      "[ Colour-blind friendly status colours]‹Colour-blind friendly status colours›",
      "<user-round: Your account, saved at once>‹Your account, saved at once›",
      "UI scale‹Size of the whole interface on this device›",
      "[100 %]‹100 %› [110 %]‹110 %› [on 120 %]‹120 %›",
      "<monitor: This device, saved at once>‹This device, saved at once›",
    ]);
    // Each group of choices has its name for whoever does not see it.
    expect(screen.getAllByRole("radiogroup").map((group) => group.getAttribute("aria-label"))).toEqual(["Theme", "UI scale", "Opens on", "Child runs", "Wiring grid", "Wiring grid size"]);
    // The section says for whom its choices are kept, not each of its rows.
    expect(section("appearance")!.slice(0, 3)).toEqual([
      "Appearance",
      "<user-round: Your account, saved at once>‹Your account, saved at once› [off <rotate-ccw>Reset to defaults]‹Everything is at its default›",
      "Runs list Always shown: Status, name‹Always shown: Status, name›",
    ]);
    expect(section("interface")).toEqual([
      "Interface",
      "<monitor: This device, saved at once>‹This device, saved at once›",
      "Single-tab mode‹Opening a pipeline or a run replaces the current tab; turning it on closes the other tabs›",
      "[ Single-tab mode]‹Single-tab mode›",
      "<monitor: This device, saved at once>‹This device, saved at once›",
      "Child runs‹How the run list opens; a row's chevron only changes the current session›",
      "[on Expanded]‹Expanded› [Collapsed]‹Collapsed›",
      "<monitor: This device, saved at once>‹This device, saved at once›",
      "Wiring grid‹How the grid shows while you draw an edge on the canvas›",
      "[Hidden]‹Hidden› [on Dots]‹Dots› [Lines]‹Lines›",
      "<monitor: This device, saved at once>‹This device, saved at once›",
      "Wiring grid size‹The step edges snap to, for every pipeline without a size of its own; existing routes are never re-snapped›",
      "[S] [on M] [L]",
      "<monitor: This device, saved at once>‹This device, saved at once›",
    ]);
    expect(BLOCKS.map((block) => look(`appearance-block-${block}`))).toEqual([
      [
        "Runs list Always shown: Status, name‹Always shown: Status, name›",
        "First line",
        "External source‹Show External source on every row of the Runs list›",
        "[on External source]‹External source›",
        "Trigger‹Show Trigger on every row of the Runs list›",
        "[on Trigger]‹Trigger›",
        "Child runs‹Show Child runs on every row of the Runs list›",
        "[ Child runs]‹Child runs›",
        "Node progress‹Show Node progress on every row of the Runs list›",
        "[ Node progress]‹Node progress›",
        "Second lineAll hidden: rows take one line",
        "Pipeline‹Show Pipeline on every row of the Runs list›",
        "[on Pipeline]‹Pipeline›",
        "Parent link‹Show Parent link on every row of the Runs list›",
        "[ Parent link]‹Parent link›",
        "Last activity‹Show Last activity on every row of the Runs list›",
        "[on Last activity]‹Last activity›",
        "Cost‹Show Cost on every row of the Runs list›",
        "[ Cost]‹Cost›",
        "<loader-circle: Running> ‹Running⏎Click to select, Shift+click for a range› Sample run‹Sample run› [Sample source] [<zap> Trigger: Sample trigger] my-pipeline‹my-pipeline› 6m",
        "Sample run · you see no run yet",
      ],
      [
        "Run canvas Always shown: Type icon, name, status, child runs of a parent node‹Always shown: Type icon, name, status, child runs of a parent node›",
        "Compact nodes‹Every card of a Run canvas on one line; the pipeline editor keeps them detailed›",
        "[ Compact nodes]‹Compact nodes›",
        "Model‹Show Model on every card of a Run canvas; the pipeline editor shows everything›",
        "[ Model]‹Model›",
        "Iteration‹Show Iteration on every card of a Run canvas; the pipeline editor shows everything›",
        "[ Iteration]‹Iteration›",
        "Elapsed time‹Show Elapsed time on every card of a Run canvas; the pipeline editor shows everything›",
        "[on Elapsed time]‹Elapsed time›",
        "Cost‹Show Cost on every card of a Run canvas; the pipeline editor shows everything›",
        "[on Cost]‹Cost›",
        "Isolation flag‹Show Isolation flag on every card of a Run canvas; the pipeline editor shows everything›",
        "[ Isolation flag]‹Isolation flag›",
        "Loop badge‹Show Loop badge on every card of a Run canvas; the pipeline editor shows everything›",
        "[on Loop badge]‹Loop badge›",
        "Agent profile marker‹Show Agent profile marker on every card of a Run canvas; the pipeline editor shows everything›",
        "[on Agent profile marker]‹Agent profile marker›",
        "<user-round: Interactive agent> <bookmark: Agent profile> plan‹plan› <circle-check: Completed>",
        "<timer> 3m 0s‹Elapsed: 3m 0s› <coins> $0.3100‹Cost: $0.3100›",
        "<icon>",
        "<bot: Agent> tdd‹tdd› ×2‹Loop region› <circle-check: Completed>",
        "<timer> 7m 0s‹Elapsed: 7m 0s› <coins> $1.24‹Cost: $1.24›",
        "<bot: Agent> docs‹docs› <circle-check: Completed>",
        "<timer> 2m 0s‹Elapsed: 2m 0s› <coins> $0.1800‹Cost: $0.1800›",
        "<icon>",
        "<network: Orchestrator> agentic tests‹agentic tests› <loader-circle: Running>",
        "<timer> 4m 0s‹Elapsed: 4m 0s› <coins> $0.6800‹Cost: $0.6800›",
        "[3 runs 2‹2 finished child runs› 1‹1 running child run›]",
        "<icon>",
        "<bot: Agent> merge‹merge› <circle: Pending>",
        "<timer> ·‹Elapsed› <coins> ·‹Cost›",
        "Sample run · you see no run yet",
      ],
      [
        "Run info tab Always shown: Name, status, alert banners‹Always shown: Name, status, alert banners›",
        "Header",
        "Read-only note‹Show Read-only note in the Info tab of a Run›",
        "[ Read-only note]‹Read-only note›",
        "Run",
        "Status‹Show Status in the Info tab of a Run›",
        "[ Status]‹Status›",
        "External source‹Show External source in the Info tab of a Run›",
        "[on External source]‹External source›",
        "Harness‹Show Harness in the Info tab of a Run›",
        "[on Harness]‹Harness›",
        "Repo‹Show Repo in the Info tab of a Run›",
        "[on Repo]‹Repo›",
        "Sandbox‹Show Sandbox in the Info tab of a Run›",
        "[on Sandbox]‹Sandbox›",
        "Runner‹Show Runner in the Info tab of a Run›",
        "[on Runner]‹Runner›",
        "Started‹Show Started in the Info tab of a Run›",
        "[on Started]‹Started›",
        "Last activity‹Show Last activity in the Info tab of a Run›",
        "[on Last activity]‹Last activity›",
        "Ended‹Show Ended in the Info tab of a Run›",
        "[on Ended]‹Ended›",
        "Trigger‹Show Trigger in the Info tab of a Run›",
        "[on Trigger]‹Trigger›",
        "Source‹Show Source in the Info tab of a Run›",
        "[on Source]‹Source›",
        "Stats",
        "Duration‹Show Duration in the Info tab of a Run›",
        "[on Duration]‹Duration›",
        "Node sessions‹Show Node sessions in the Info tab of a Run›",
        "[ Node sessions]‹Node sessions›",
        "Changes‹Show Changes in the Info tab of a Run›",
        "[on Changes]‹Changes›",
        "Est. cost‹Show Est. cost in the Info tab of a Run›",
        "[on Est. cost]‹Est. cost›",
        "Pipeline",
        "Graph‹Show Graph in the Info tab of a Run›",
        "[ Graph]‹Graph›",
        "<loader-circle: Running> my-pipeline‹my-pipeline› ple-run‹sample-run›",
        "[<chevron-down> Run]",
        "External source‹External source› Sample source sample‹Sample source (sample) · #/›",
        "Harness‹Harness› claude-code‹claude-code›",
        "Repo‹Repo› my-repo‹my-repo›",
        "Sandbox‹Sandbox› full‹Docker sandbox (full)›",
        "Started‹Started› 14 min ago",
        "Last activity‹Last activity› 14 min ago",
        "Source‹Source› main 3↑ 0↓‹3↑ commits on pdo/run-…run since the fork⏎0↓ arrived on the source: main +0⏎Fork c2f81a0 · local refs, remote as of no fetch on record›‹main›",
        "Fork‹Fork› c2f81a0 never fetched [<refresh-cw> Fetch all remotes]‹c2f81a0›",
        "[<chevron-down> Stats]",
        "<clock> 14m 0s‹Duration› <git-compare> [+482 −37]‹Changes · 9 files› <coins> ~$2.41‹~$2.41⏎Estimate from local Claude Code token usage × public list prices — not an invoice.›‹Estimate from local Claude Code token usage × public list prices — not an invoice.›",
        "[<chevron-down> Pipeline]",
        "Name‹Name› my-pipeline‹my-pipeline›",
        "Prompt‹Prompt› Yes‹Prompt required›",
        "Wait started‹Wait started› No‹Wait for started nodes›",
        "Wiring grid‹Wiring grid› Global (M)",
        "[<chevron-down> Variables 0]",
        "<variable> None",
        "Sample run · you see no run yet",
      ],
      [
        "Node panel Always shown: Header, banners, I/O and Transcript tabs, Approve‹Always shown: Header, banners, I/O and Transcript tabs, Approve›",
        "Opens on‹What a node's panel opens on: its conversation with the agent, or its terminal. A script node always shows its terminal›",
        "[on <square-terminal> Terminal]‹Terminal› [<messages-square> Conversation]‹Conversation›",
        "[on <square-terminal> Terminal] [<messages-square> Conversation]",
        "> Shall I add the tabs?",
        "Yes, go ahead.",
        "● Edit(src/panel.tsx)",
        "⎿ Updated with 12 additions",
        "Sample agent node",
      ],
      [
        "Chat mode Always shown: one section per node, its separator, the components‹Always shown: one section per node, its separator, the components›",
        "Show the brief in the thread‹The instructions PDO gave each node, folded on a line under its separator›",
        "[ Show the brief in the thread]‹Show the brief in the thread›",
        "<user-round: Interactive agent> Reviewer‹Reviewer› <circle-check: Completed> iteration 1 12:08 PM → 12:12 PM‹12:08 PM → 12:12 PM› 4m 0s",
        "I am the Reviewer. I read the Analyst's comparison.",
        "A section of the thread",
      ],
      [
        "Triggers list Always shown: Name, enable switch, last result‹Always shown: Name, enable switch, last result›",
        "Pipeline‹Show Pipeline on every row of the Triggers list›",
        "[on Pipeline]‹Pipeline›",
        "Last fired‹Show Last fired on every row of the Triggers list›",
        "[ Last fired]‹Last fired›",
        "Next fire‹Show Next fire on every row of the Triggers list›",
        "[on Next fire]‹Next fire›",
        "Guard‹Show Guard on every row of the Triggers list›",
        "[on Guard]‹Guard›",
        "Overlap‹Show Overlap on every row of the Triggers list›",
        "[ Overlap]‹Overlap›",
        "[on Disable trigger]‹Disable trigger› Nightly review‹Nightly review› <shield-question-mark> <circle-check: Last outcome: Fired",
        "Last fired Jan 1, 17:00 UTC> ‹Last outcome: Fired⏎Last fired Jan 1, 17:00 UTC⏎Click to select, Shift+click for a range› my-pipeline‹my-pipeline› <calendar-clock> 7h‹Next fire in 7h⏎daily at 03:00 UTC›",
        "Sample trigger · you see no trigger yet",
      ],
      [
        "Pipelines list Always shown: Name, select control‹Always shown: Name, select control›",
        "Version‹Show Version on every row of the Pipelines list›",
        "[on Version]‹Version›",
        "Draft marker‹Show Draft marker on every row of the Pipelines list›",
        "[on Draft marker]‹Draft marker›",
        "Modified‹Show Modified on every row of the Pipelines list›",
        "[on Modified]‹Modified›",
        "Validation‹Show Validation on every row of the Pipelines list›",
        "[on Validation]‹Validation›",
        "<workflow> ‹Select my-pipeline⏎Shift+click for a range› my-pipeline‹my-pipeline› <globe> All v3‹Version 3› draft: 2 changes 1 Jan‹Edited 1/1/2026, 8:00:00 AM›",
        "Sample pipeline · you see no pipeline yet",
      ],
    ]);
  });

  it("previews the person's own runs, triggers and pipelines, with the marks of the extensions", async () => {
    serveRun();
    serveMarks();
    useEditStore.setState({ pipelines: PIPELINES });
    await open({ entities: { runs: RUNS, triggers: TRIGGERS, projects: [] } });
    await settle(1000);
    expect(["runs-list", "run-canvas", "run-info", "triggers-list", "pipelines-list"].map(preview)).toEqual([
      [
        "[<chevron-down> Collapse child runs]‹Collapse child runs› <circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› parent‹parent› [Demo] [<zap> Trigger: nightly] implement‹implement› mark yesterday",
        "<circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› child‹child› implement‹implement› mark yesterday",
        "Your most recent run, and a parent with its child",
      ],
      [
        "<bot: Agent> plan‹plan› <circle-check: Completed>",
        "<timer> 3m 0s‹Elapsed: 3m 0s› <coins> $0.3100‹Cost: $0.3100›",
        "<icon>",
        "<bot: Agent> tdd‹tdd› <circle-check: Completed>",
        "<timer> 7m 0s‹Elapsed: 7m 0s› <coins> $1.24‹Cost: $1.24›",
        "<bot: Agent> <bookmark: Agent profile> docs‹docs› <circle-check: Completed>",
        "<timer> 2m 0s‹Elapsed: 2m 0s› <coins> $0.1800‹Cost: $0.1800›",
        "<icon>",
        "<network: Orchestrator> dispatch‹dispatch› <circle-check: Completed>",
        "<timer> 4m 0s‹Elapsed: 4m 0s› <coins> $0.6800‹Cost: $0.6800›",
        "[2 runs 1‹1 finished child run› 1‹1 running child run›]",
        "<icon>",
        "<bot: Agent> merge‹merge› <circle-x: Failed>",
        "<timer> 1m 0s‹Elapsed: 1m 0s› <coins> $0.0500‹Cost: $0.0500›",
        "Your most recent run · implement",
      ],
      [
        "<circle-x: Failed> implement‹implement› parent‹parent›",
        "<circle-x> Failed node `merge` exited 1‹node `merge` exited 1›",
        "[<chevron-down> Run]",
        "External source‹External source› Demo demo‹Demo (demo) · #/x›",
        "Harness‹Harness› claude‹claude›",
        "Repo‹Repo› /code/shop‹/code/shop›",
        "Sandbox‹Sandbox› full‹Docker sandbox (full)›",
        "Runner‹Runner› gpu-1‹gpu-1›",
        "Started‹Started› 22 h ago",
        "Last activity‹Last activity› 21 h ago",
        "Ended‹Ended› 21 h ago",
        "Trigger‹Trigger› nightly‹nightly›",
        "Source‹Source› main 3↑ 1↓‹3↑ commits on pdo/run-parent since the fork⏎1↓ arrived on the source: main +1⏎Fork c2f81a0 · local refs, remote as of no fetch on record⏎Merging back will need a merge or rebase.›‹main›",
        "Fork‹Fork› c2f81a0 never fetched [<refresh-cw> Fetch all remotes]‹c2f81a0›",
        "[<chevron-down> Stats]",
        "<clock> 14m 0s‹Duration› <git-compare> —‹Changes› <coins> —‹Est. cost›",
        "[<chevron-down> Mark info] <puzzle>Demo‹Extension Demo›",
        "mark",
        "[<chevron-down> Pipeline]",
        "Name‹Name› implement‹implement›",
        "Prompt‹Prompt› Yes‹Prompt required›",
        "Wait started‹Wait started› No‹Wait for started nodes›",
        "Wiring grid‹Wiring grid› Global (M)",
        "[<chevron-down> Variables 0]",
        "<variable> None",
        "Your most recent run · implement",
      ],
      [
        "[on Disable trigger]‹Disable trigger› Nightly‹Nightly› mark <shield-question-mark> <circle-check: Last outcome: Fired",
        "Last fired Jan 2, 03:00 UTC> ‹Last outcome: Fired⏎Last fired Jan 2, 03:00 UTC⏎Click to select, Shift+click for a range› implement‹implement› <calendar-clock> 17h‹Next fire in 17h⏎daily at 03:00 UTC›",
        "[ Enable trigger]‹Enable trigger› Weekly‹Weekly› mark <circle: Never fired> ‹Never fired⏎Click to select, Shift+click for a range› review‹review› <calendar-clock> off‹Disabled⏎0 3 * * 1 UTC›",
        "Your triggers",
      ],
      [
        "<workflow> ‹Select implement⏎Shift+click for a range› implement‹implement› <globe> All v4‹Version 4› mark 1 Jan‹Edited 1/1/2026, 9:00:00 AM›",
        "<workflow> ‹Select review⏎Shift+click for a range› review‹review› <flask-conical> 0 draft: 1 change mark 31 Dec‹Edited 12/31/2025, 9:00:00 AM›",
        "Your pipelines",
      ],
    ]);
    expect(switches().filter((id) => id.includes("demo")).map((id) => [id, row(id), at(`setting-row-${id}`).querySelector(".set-row__name")!.textContent])).toEqual([
      ["runs.list.ext.demo:run", "[on Demo · Mark run]", "Demo · Mark run"],
      ["runs.list.ext.demo:people", "[ Demo · Mark people]", "Demo · Mark people"],
      ["run.canvas.ext.demo:marker", "[on Demo · Mark marker]", "Demo · Mark marker"],
      ["run.info.ext.demo:info", "[on Demo · Mark info]", "Demo · Mark info"],
      ["triggers.list.ext.demo:trigger", "[on Demo · Mark trigger]", "Demo · Mark trigger"],
      ["pipelines.list.ext.demo:pipeline", "[on Demo · Mark pipeline]", "Demo · Mark pipeline"],
    ]);
    expect(BLOCKS.map((block) => [...at(`appearance-block-${block}`).querySelectorAll(".set-ablock__group")].map((group) => lookAt(group)!.join(" ")))).toEqual([
      ["First line", "Second lineAll hidden: rows take one line"],
      ["ExtensionsStart and End of a Run"],
      ["Header", "Run", "Stats", "Pipeline", "Extension sections"],
      [],
      [],
      ["Extensions"],
      ["Extensions"],
    ]);
    // From a card to the next, one to two, two to one: a fork has its two cards side by side.
    expect([...document.querySelectorAll<HTMLElement>(".set-preview__row")].map((row) => `${row.children.length}${"fork" in row.dataset ? " fork" : ""}`)).toEqual(["1", "2 fork", "1", "1"]);
    expect([...document.querySelectorAll(".set-preview__wires path")].map((wire) => wire.getAttribute("d"))).toEqual(["M222,0 V10 M111,10 H333 M111,10 V24 M333,10 V24", "M111,0 V10 M333,0 V10 M111,10 H333 M222,10 V24", "M222,0 V24"]);
    // The previews are pictures: nothing in them answers.
    expect([...document.querySelectorAll(".set-preview")].every((figure) => figure.querySelector("[inert]") !== null)).toBe(true);
  });

  it("opens only the parent whose child it shows", async () => {
    await open({ entities: { runs: [run("newest", "13:00"), run("parent", "12:00"), run("child", "12:10", { parent_run_id: "parent" }), run("nightly", "11:00", { triggered_by: "nightly" }), run("nightly-child", "11:10", { parent_run_id: "nightly" })], triggers: [], projects: [] } });
    expect(preview("runs-list")).toEqual([
      "<circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› newest‹newest› implement‹implement› yesterday",
      "[<chevron-right> Expand child runs]‹Expand child runs› <circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› nightly‹nightly› [<zap> Trigger: nightly] implement‹implement› yesterday",
      "[<chevron-down> Collapse child runs]‹Collapse child runs› <circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› parent‹parent› implement‹implement› yesterday",
      "<circle-check: Completed> ‹Completed⏎Click to select, Shift+click for a range› child‹child› implement‹implement› yesterday",
      "Your most recent run, a triggered run, and a parent with its child",
    ]);
  });

  it("falls back on the sample when the most recent Run cannot be read, and draws its fields without its graph", async () => {
    daemon.on("GET /runs/parent", refuse("gone", 404));
    const view = await open({ entities: { runs: RUNS, triggers: [] } });
    const captions = () => ["run-canvas", "run-info"].map((block) => preview(block)!.at(-1));
    expect(captions()).toEqual(["Sample run", "Sample run"]);
    view.unmount();
    serveRun();
    daemon.on("GET /runs/parent/pipeline", refuse("gone", 404));
    await open({ entities: { runs: RUNS, triggers: [] } });
    expect(captions()).toEqual(["Sample run", "Your most recent run · implement"]);
  });
});

describe("the switches of an element", () => {
  it("hides each one at once in its preview, and keeps only what differs from the default", async () => {
    serveRun();
    serveMarks();
    useEditStore.setState({ pipelines: PIPELINES });
    await open({ entities: { runs: RUNS, triggers: TRIGGERS, projects: [] } });
    const all = switches();
    const effects: unknown[] = [];
    const drawn = (id: string) => document.querySelectorAll(`[data-element="${id}"]`).length;
    for (const id of all) {
      const before = drawn(id);
      await flip(id);
      effects.push([`${at(`setting-row-${id}-changed`).title.replace("Default: ", "")} by default`, row(id).replace("changed ", ""), `${before} -> ${drawn(id)}`, ...Object.entries(kept().elements).at(-1)!]);
    }
    expect(effects).toEqual([
      ["Shown by default", "[ External source]", "1 -> 0", "runs.list.external-source", false],
      ["Shown by default", "[ Trigger]", "1 -> 0", "runs.list.trigger", false],
      ["Hidden by default", "[on Child runs]", "0 -> 1", "runs.list.child-pills", true],
      ["Hidden by default", "[on Node progress]", "0 -> 1", "runs.list.node-pips", true],
      ["Shown by default", "[ Pipeline]", "2 -> 0", "runs.list.pipeline", false],
      ["Hidden by default", "[on Parent link]", "0 -> 1", "runs.list.parent", true],
      ["Shown by default", "[ Last activity]", "2 -> 0", "runs.list.duration", false],
      ["Hidden by default", "[on Cost]", "0 -> 1", "runs.list.cost", true],
      ["Shown by default", "[ Demo · Mark run]", "2 -> 0", "runs.list.ext.demo:run", false],
      ["Hidden by default", "[on Demo · Mark people]", "0 -> 2", "runs.list.ext.demo:people", true],
      ["Hidden by default", "[on Model]", "0 -> 5", "run.canvas.agent", true],
      ["Hidden by default", "[on Iteration]", "0 -> 5", "run.canvas.iteration", true],
      ["Shown by default", "[ Elapsed time]", "5 -> 0", "run.canvas.elapsed", false],
      ["Shown by default", "[ Cost]", "5 -> 0", "run.canvas.cost", false],
      ["Hidden by default", "[on Isolation flag]", "0 -> 1", "run.canvas.isolation", true],
      ["Shown by default", "[ Loop badge]", "0 -> 0", "run.canvas.loop", false],
      ["Shown by default", "[ Agent profile marker]", "1 -> 0", "run.canvas.profile", false],
      ["Shown by default", "[ Demo · Mark marker]", "0 -> 0", "run.canvas.ext.demo:marker", false],
      ["Hidden by default", "[on Read-only note]", "0 -> 1", "run.info.note", true],
      ["Hidden by default", "[on Status]", "0 -> 1", "run.info.status", true],
      ["Shown by default", "[ External source]", "1 -> 0", "run.info.external-source", false],
      ["Shown by default", "[ Harness]", "1 -> 0", "run.info.harness", false],
      ["Shown by default", "[ Repo]", "1 -> 0", "run.info.repo", false],
      ["Shown by default", "[ Sandbox]", "1 -> 0", "run.info.sandbox", false],
      ["Shown by default", "[ Runner]", "1 -> 0", "run.info.runner", false],
      ["Shown by default", "[ Started]", "1 -> 0", "run.info.started", false],
      ["Shown by default", "[ Last activity]", "1 -> 0", "run.info.last-activity", false],
      ["Shown by default", "[ Ended]", "1 -> 0", "run.info.ended", false],
      ["Shown by default", "[ Trigger]", "1 -> 0", "run.info.trigger", false],
      ["Shown by default", "[ Source]", "1 -> 0", "run.info.source", false],
      ["Shown by default", "[ Duration]", "1 -> 0", "run.info.duration", false],
      ["Hidden by default", "[on Node sessions]", "0 -> 1", "run.info.sessions", true],
      ["Shown by default", "[ Changes]", "1 -> 0", "run.info.changes", false],
      ["Shown by default", "[ Est. cost]", "1 -> 0", "run.info.cost", false],
      ["Hidden by default", "[on Graph]", "0 -> 2", "run.info.graph", true],
      ["Shown by default", "[ Demo · Mark info]", "1 -> 0", "run.info.ext.demo:info", false],
      ["Shown by default", "[ Pipeline]", "2 -> 0", "triggers.list.pipeline", false],
      ["Hidden by default", "[on Last fired]", "0 -> 1", "triggers.list.last", true],
      ["Shown by default", "[ Next fire]", "2 -> 0", "triggers.list.next", false],
      ["Shown by default", "[ Guard]", "1 -> 0", "triggers.list.guard", false],
      ["Hidden by default", "[on Overlap]", "0 -> 2", "triggers.list.overlap", true],
      ["Shown by default", "[ Demo · Mark trigger]", "2 -> 0", "triggers.list.ext.demo:trigger", false],
      ["Shown by default", "[ Version]", "1 -> 0", "pipelines.list.version", false],
      ["Shown by default", "[ Draft marker]", "1 -> 0", "pipelines.list.draft", false],
      ["Shown by default", "[ Modified]", "2 -> 0", "pipelines.list.modified", false],
      ["Shown by default", "[ Validation]", "2 -> 0", "pipelines.list.validation", false],
      ["Shown by default", "[ Demo · Mark pipeline]", "2 -> 0", "pipelines.list.ext.demo:pipeline", false],
    ]);
    expect([look("appearance-reset"), BLOCKS.map((block) => preview(block)!.length)]).toEqual([["[<rotate-ccw>Reset to defaults · 47]‹Put every choice of this section back to its default›"], [3, 15, 16, 6, 3, 4, 3]]);
    await click("appearance-reset");
    expect([kept(), look("appearance-reset"), shown(`setting-row-${all[0]}-changed`)]).toEqual([{ version: 1, elements: {  } }, ["[off <rotate-ccw>Reset to defaults]‹Everything is at its default›"], false]);
    // Back to its default, a switch leaves nothing behind.
    await flip(all[0]);
    await flip(all[0]);
    expect(kept()).toEqual({ version: 1, elements: {  } });
  });

  it("points at its element in the preview, a hidden one coming back as a ghost, for the mouse and the keyboard", async () => {
    serveRun();
    serveMarks();
    useEditStore.setState({ pipelines: PIPELINES });
    await open({ entities: { runs: RUNS, triggers: TRIGGERS, projects: [] } });
    await settle(1000);
    const pointed: unknown[] = [];
    for (const id of switches()) {
      const place = at(`setting-row-${id}`).parentElement!;
      fireEvent.pointerEnter(place);
      const by = rung();
      expect([id, [...document.querySelectorAll("[data-pointing]")].map((p) => p === place)]).toEqual([id, [true]]);
      fireEvent.pointerLeave(place);
      expect([id, rung()]).toEqual([id, ""]);
      await flip(id);
      fireEvent.focus(place.querySelector("[role=switch]")!);
      pointed.push([by, rung()]);
      fireEvent.blur(place.querySelector("[role=switch]")!);
      await flip(id);
    }
    expect(pointed).toEqual([
      ["runs.list.external-source x1", "runs.list.external-source ghost x1"],
      ["runs.list.trigger x1", "runs.list.trigger ghost x1"],
      ["runs.list.child-pills ghost x1", "runs.list.child-pills x1"],
      ["runs.list.node-pips ghost x1", "runs.list.node-pips x1"],
      ["runs.list.pipeline x2", "runs.list.pipeline ghost x2"],
      ["runs.list.parent ghost x1", "runs.list.parent x1"],
      ["runs.list.duration x2", "runs.list.duration ghost x2"],
      ["runs.list.cost ghost x1", "runs.list.cost x1"],
      ["runs.list.ext.demo:run x2", "runs.list.ext.demo:run ghost x2"],
      ["runs.list.ext.demo:people ghost x2", "runs.list.ext.demo:people x2"],
      ["run.canvas.agent ghost x5", "run.canvas.agent x5"],
      ["run.canvas.iteration ghost x5", "run.canvas.iteration x5"],
      ["run.canvas.elapsed x5", "run.canvas.elapsed ghost x5"],
      ["run.canvas.cost x5", "run.canvas.cost ghost x5"],
      ["run.canvas.isolation ghost x1", "run.canvas.isolation x1"],
      ["", ""],
      ["run.canvas.profile x1", "run.canvas.profile ghost x1"],
      ["", ""],
      ["run.info.note ghost x1", "run.info.note x1"],
      ["run.info.status ghost x1", "run.info.status x1"],
      ["run.info.external-source x1", "run.info.external-source ghost x1"],
      ["run.info.harness x1", "run.info.harness ghost x1"],
      ["run.info.repo x1", "run.info.repo ghost x1"],
      ["run.info.sandbox x1", "run.info.sandbox ghost x1"],
      ["run.info.runner x1", "run.info.runner ghost x1"],
      ["run.info.started x1", "run.info.started ghost x1"],
      ["run.info.last-activity x1", "run.info.last-activity ghost x1"],
      ["run.info.ended x1", "run.info.ended ghost x1"],
      ["run.info.trigger x1", "run.info.trigger ghost x1"],
      ["run.info.source x1", "run.info.source ghost x1"],
      ["run.info.duration x1", "run.info.duration ghost x1"],
      ["run.info.sessions ghost x1", "run.info.sessions x1"],
      ["run.info.changes x1", "run.info.changes ghost x1"],
      ["run.info.cost x1", "run.info.cost ghost x1"],
      ["run.info.graph ghost x2", "run.info.graph x2"],
      ["run.info.ext.demo:info x1", "run.info.ext.demo:info ghost x1"],
      ["triggers.list.pipeline x2", "triggers.list.pipeline ghost x2"],
      ["triggers.list.last ghost x1", "triggers.list.last x1"],
      ["triggers.list.next x2", "triggers.list.next ghost x2"],
      ["triggers.list.guard x1", "triggers.list.guard ghost x1"],
      ["triggers.list.overlap ghost x2", "triggers.list.overlap x2"],
      ["triggers.list.ext.demo:trigger x2", "triggers.list.ext.demo:trigger ghost x2"],
      ["pipelines.list.version x1", "pipelines.list.version ghost x1"],
      ["pipelines.list.draft x1", "pipelines.list.draft ghost x1"],
      ["pipelines.list.modified x2", "pipelines.list.modified ghost x2"],
      ["pipelines.list.validation x2", "pipelines.list.validation ghost x2"],
      ["pipelines.list.ext.demo:pipeline x2", "pipelines.list.ext.demo:pipeline ghost x2"],
    ]);
  });

  it("puts a row on one line once its second line is hidden, brought back as a ghost while one of its elements is pointed at", async () => {
    serveMarks();
    useEditStore.setState({ pipelines: PIPELINES });
    await open({ entities: { runs: RUNS, triggers: TRIGGERS, projects: [] } });
    /** Each row of the lists: how many lines the choices give it, how many it shows. */
    const lines = () => [...document.querySelectorAll<HTMLElement>(".set-preview__list [data-lines]")].map((r) => `${r.dataset.lines}${r.dataset.ghostLine === undefined ? "" : " ghost"}/${r.querySelector(".lp-l2") ? 2 : 1}`).join(" ");
    const steps: string[] = [lines()];
    const second = switches().filter((id) => /^(runs|triggers|pipelines)\.list\./.test(id) && !/trigger$|external-source|child-pills|node-pips|guard|validation/.test(id));
    for (const id of second) if (row(id).includes("[on ")) await flip(id);
    steps.push(lines());
    expect(steps).toEqual(["2/2 2/2 2/2 2/2 2/2 2/2", "1/1 1/1 1/1 1/1 1/1 1/1"]);
    const pointed: [string, string][] = [];
    for (const id of switches().filter((id) => /\.list\./.test(id))) {
      const place = at(`setting-row-${id}`).parentElement!;
      fireEvent.pointerEnter(place);
      if (lines() !== steps[1]) pointed.push([id, lines()]);
      fireEvent.pointerLeave(place);
    }
    expect([pointed, lines() === steps[1]]).toEqual([
      [
        ["runs.list.pipeline", "1 ghost/2 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["runs.list.parent", "1/1 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["runs.list.duration", "1 ghost/2 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["runs.list.cost", "1 ghost/2 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["runs.list.ext.demo:run", "1 ghost/2 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["runs.list.ext.demo:people", "1 ghost/2 1 ghost/2 1/1 1/1 1/1 1/1"],
        ["triggers.list.pipeline", "1/1 1/1 1 ghost/2 1 ghost/2 1/1 1/1"],
        ["triggers.list.last", "1/1 1/1 1 ghost/2 1/1 1/1 1/1"],
        ["triggers.list.next", "1/1 1/1 1 ghost/2 1 ghost/2 1/1 1/1"],
        ["pipelines.list.version", "1/1 1/1 1/1 1/1 1 ghost/2 1/1"],
        ["pipelines.list.draft", "1/1 1/1 1/1 1/1 1/1 1 ghost/2"],
        ["pipelines.list.modified", "1/1 1/1 1/1 1/1 1 ghost/2 1 ghost/2"],
        ["pipelines.list.ext.demo:pipeline", "1/1 1/1 1/1 1/1 1 ghost/2 1 ghost/2"],
      ],
      true,
    ]);
  });

  it("draws no mark of an extension on a sample", async () => {
    serveMarks();
    const asked: string[] = [];
    daemon.on("GET /runs/costs", () => (asked.push("costs"), { runs: [] }));
    await open();
    expect([shown("mark"), document.querySelectorAll(".set-preview[data-sample]").length, switches().filter((id) => id.includes("demo")).length]).toEqual([false, 7, 6]);
    // A sample has its own cost.
    await flip("runs.list.cost");
    await settle(1000);
    // Its age is counted from the last drawing: a minute more or less.
    expect([preview("runs-list")![0].replace(/ \d+m /, " "), asked]).toEqual([
      "<loader-circle: Running> ‹Running⏎Click to select, Shift+click for a range› Sample run‹Sample run› [Sample source] [<zap> Trigger: Sample trigger] my-pipeline‹my-pipeline› $0.42‹Cost (estimate)›",
      [],
    ]);
    // On one line, pointing at the switch of a mark it does not have brings no empty line.
    for (const id of ["cost", "pipeline", "duration", "ext.demo:run"]) await flip(`runs.list.${id}`);
    const pointed = (id: string) => {
      fireEvent.pointerEnter(at(`setting-row-${id}`).parentElement!);
      const sample = at("appearance-preview-runs-list").querySelector<HTMLElement>("[data-lines]")!;
      const lines = `${sample.dataset.lines}${sample.dataset.ghostLine === undefined ? "" : " ghost"}`;
      fireEvent.pointerLeave(at(`setting-row-${id}`).parentElement!);
      return lines;
    };
    expect(["runs.list.ext.demo:run", "runs.list.pipeline"].map(pointed)).toEqual(["1", "1 ghost"]);
  });
});

describe("the compact cards", () => {
  it("take the hand over the switches of a card, and say why", async () => {
    serveMarks();
    await open();
    await flip("compact-nodes");
    expect([kept(), look("appearance-block-run-canvas")]).toEqual([
      { version: 1, elements: {  }, compact_nodes: true },
      [
        "Run canvas Always shown: Type icon, name, status, child runs of a parent node‹Always shown: Type icon, name, status, child runs of a parent node›",
        "Compact nodes‹Every card of a Run canvas on one line; the pipeline editor keeps them detailed›",
        "changed‹Default: Off› [on Compact nodes]‹Compact nodes›",
        "Model‹Show Model on every card of a Run canvas; the pipeline editor shows everything›",
        "[off Model]‹Model›",
        "Iteration‹Show Iteration on every card of a Run canvas; the pipeline editor shows everything›",
        "[off Iteration]‹Iteration›",
        "Elapsed time‹Show Elapsed time on every card of a Run canvas; the pipeline editor shows everything›",
        "[off on Elapsed time]‹Elapsed time›",
        "Cost‹Show Cost on every card of a Run canvas; the pipeline editor shows everything›",
        "[off on Cost]‹Cost›",
        "Isolation flag‹Show Isolation flag on every card of a Run canvas; the pipeline editor shows everything›",
        "[off Isolation flag]‹Isolation flag›",
        "Loop badge‹Show Loop badge on every card of a Run canvas; the pipeline editor shows everything›",
        "[off on Loop badge]‹Loop badge›",
        "Agent profile marker‹Show Agent profile marker on every card of a Run canvas; the pipeline editor shows everything›",
        "[off on Agent profile marker]‹Agent profile marker›",
        "ExtensionsStart and End of a Run",
        "Demo · Mark marker‹Show Demo · Mark marker on the Start and End of a Run canvas; the pipeline editor shows none›",
        "[on Demo · Mark marker]‹Demo · Mark marker›",
        "Compact nodes is on: cards show their icon, name and status only.",
        "<user-round: Interactive agent> plan‹plan› <circle-check: Completed>",
        "<icon>",
        "<bot: Agent> tdd‹tdd› <circle-check: Completed>",
        "<bot: Agent> docs‹docs› <circle-check: Completed>",
        "<icon>",
        "<network: Orchestrator> agentic tests‹agentic tests› <loader-circle: Running>",
        "[3 runs 2‹2 finished child runs› 1‹1 running child run›]",
        "<icon>",
        "<bot: Agent> merge‹merge› <circle: Pending>",
        "Sample run · you see no run yet",
      ],
    ]);
    const cards = switches().filter((id) => at(`setting-row-${id}`).querySelector("[role=switch][disabled], [role=switch][aria-disabled=true]"));
    fireEvent.pointerEnter(at(`setting-row-${cards[0]}`).parentElement!);
    expect([cards, rung(), look("appearance-reset")]).toEqual([
      ["run.canvas.agent", "run.canvas.iteration", "run.canvas.elapsed", "run.canvas.cost", "run.canvas.isolation", "run.canvas.loop", "run.canvas.profile"],
      "",
      ["[<rotate-ccw>Reset to defaults · 1]‹Put every choice of this section back to its default›"],
    ]);
    // The marks of an extension on Start and End are not on a card: their switch still answers.
    await flip("run.canvas.ext.demo:marker");
    expect([row("run.canvas.ext.demo:marker"), kept()]).toEqual(["changed [ Demo · Mark marker]", { version: 1, elements: { "run.canvas.ext.demo:marker": false }, compact_nodes: true }]);
  });

  it("zoom out to fit a narrow frame, never in", async () => {
    let fit = () => {};
    vi.stubGlobal("ResizeObserver", class {
      constructor(call: () => void) {
        fit = call;
      }
      observe() {}
      disconnect() {}
    });
    let width = 222;
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => width);
    await open();
    const stage = document.querySelector<HTMLElement>(".set-preview__canvas > .set-preview__stage")!;
    const zoom = async (to: number) => {
      width = to;
      fit();
      await settle();
      return stage.style.getPropertyValue("zoom");
    };
    expect([await zoom(222), await zoom(900), await zoom(0)]).toEqual(["0.5", "", ""]);
  });
});

describe("the choices of the person and of the device", () => {
  it("keeps the theme, the panel and the chat for the account", async () => {
    await open();
    const steps: unknown[] = [];
    const root = () => Object.values(document.documentElement.dataset).join(" ");
    await click(at("theme-select").querySelectorAll("button")[1]);
    steps.push([row("theme"), kept(), root()]);
    await flip("dark-mode");
    steps.push([row("dark-mode"), kept(), root()]);
    await flip("colour-blind-status");
    steps.push([row("colour-blind-status"), kept(), root()]);
    // The device keeps a copy, for the first paint of the next visit.
    const copies = () => ["theme", "mode", "colourBlindStatus", "compactNodes"].map((key) => localStorage.getItem(`pdo.ui.${key}`));
    await flip("compact-nodes");
    steps.push(copies());
    await flip("compact-nodes");
    await flip("colour-blind-status");
    steps.push([copies(), root()]);
    await flip("colour-blind-status");
    await flip("dark-mode");
    steps.push([row("dark-mode"), kept().dark_mode, root()]);
    await flip("dark-mode");
    await click(at("setting-row-node-panel").querySelectorAll("button")[1]);
    steps.push([row("node-panel"), kept().elements, preview("node-panel")]);
    await flip("chat-brief");
    steps.push([row("chat-brief"), kept().elements, preview("chat-mode")]);
    expect(steps).toEqual([
      ["[Acogni] [on Classic]", { version: 1, elements: {  }, theme: "classic" }, "classic dark"],
      ["[ Dark mode]", { version: 1, elements: {  }, theme: "classic", dark_mode: false }, "classic light"],
      [
        "[on Colour-blind friendly status colours]",
        { version: 1, elements: {  }, theme: "classic", dark_mode: false, colour_blind_status: true },
        "classic light colour-blind",
      ],
      ["classic", "light", "true", "true"],
      [["classic", "light", null, "false"], "classic light"],
      ["[on Dark mode]", undefined, "classic dark colour-blind"],
      [
        "changed [<square-terminal> Terminal] [on <messages-square> Conversation]",
        { "run.node.conversation": true },
        [
          "[<square-terminal> Terminal] [on <messages-square> Conversation]",
          "[<chevron-right> Instructions PDO gave the agent]",
          "[<circle-check> Read · src/panel.tsx‹src/panel.tsx› +1 <chevron-right>]",
          "The panel reads the transcript. Shall I add the tabs?",
          "Yes, go ahead.",
          "Sample agent node",
        ],
      ],
      [
        "changed [on Show the brief in the thread]",
        { "run.node.conversation": true, "run.chat.brief": true },
        [
          "<user-round: Interactive agent> Reviewer‹Reviewer› <circle-check: Completed> iteration 1 12:08 PM → 12:12 PM‹12:08 PM → 12:12 PM› 4m 0s",
          "[<chevron-right> Instructions PDO gave the agent]",
          "I am the Reviewer. I read the Analyst's comparison.",
          "A section of the thread",
        ],
      ],
    ]);
    expect(look("appearance-reset")).toEqual(["[<rotate-ccw>Reset to defaults · 2]‹Put every choice of this section back to its default›"]);
  });

  it("keeps the sizes and the ways of the interface on the device", async () => {
    // The page opens on what the device kept.
    localStorage.setItem("pdo.ui.childRunsExpanded", "false");
    await open();
    const opened = row("child-runs");
    const keep = async (id: string, choice: number) => {
      const before = { ...localStorage };
      await click(at(`setting-row-${id}`).querySelectorAll("button")[choice]);
      const changed = Object.keys(localStorage).filter((key) => localStorage.getItem(key) !== before[key]);
      return [row(id), changed.map((key) => `${key}=${localStorage.getItem(key)}`)];
    };
    const steps: unknown[] = [];
    for (const [id, choice] of [["ui-scale", 0], ["child-runs", 0], ["child-runs", 1], ["wiring-grid", 2], ["wiring-grid-size", 0], ["tabs-disabled", 0]] as [string, number][]) steps.push(await keep(id, choice));
    // At once in the page around: the zoom, the canvas, the tabs.
    const around = () => [document.documentElement.style.getPropertyValue("--app-zoom"), useWiringStore.getState().gridFeedback, useWiringStore.getState().defaultGridSize, useEditStore.getState().singleTabMode];
    steps.push(around(), await keep("tabs-disabled", 0), around());
    expect([opened, steps, daemon.sent(/PUT/)]).toEqual([
      "[Expanded] [on Collapsed]",
      [
        ["[on 100 %] [110 %] [120 %]", ["pdo.ui.scale=100"]],
        ["[on Expanded] [Collapsed]", ["pdo.ui.childRunsExpanded=true"]],
        ["[Expanded] [on Collapsed]", ["pdo.ui.childRunsExpanded=false"]],
        ["[Hidden] [Dots] [on Lines]", ["pdo.ui.wiringGridFeedback=\"lines\""]],
        ["[on S] [M] [L]", ["pdo.ui.wiringGridSize=\"S\""]],
        ["[on Single-tab mode]", ["pdo.ui.tabsDisabled=true"]],
        ["1", "lines", "S", true],
        ["[ Single-tab mode]", ["pdo.ui.tabsDisabled=false"]],
        ["1", "lines", "S", false],
      ],
      [],
    ]);
    const sizes: unknown[] = [];
    for (const size of at("setting-row-wiring-grid-size").querySelectorAll("button")) {
      fireEvent.mouseMove(size);
      fireEvent.focus(size);
      await settle(1000);
      sizes.push(lookAt("tooltip-content"));
      fireEvent.blur(size);
      fireEvent.mouseLeave(size);
      await settle(1000);
    }
    expect(sizes).toEqual([["S, 20 px"], ["M, 30 px"], ["L, 40 px"]]);
  });

  it("shows a choice that could not be kept all the same, and says so at each try", async () => {
    await open();
    daemon.on("PUT /actors/me/appearance", refuse("down", 500));
    await flip("chat-brief");
    await flip("compact-nodes");
    expect([row("chat-brief"), toasts()]).toEqual(["changed [on Show the brief in the thread]", ["error: Saving appearance failed: down", "error: Saving appearance failed: down"]]);
  });
});
