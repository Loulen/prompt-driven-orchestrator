import { act, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { hostReactMajor } from "../shared/extensions/shared";
import { markTourDone } from "../lib/tourMemory";
import { TOUR_CATALOG } from "../lib/tours";
import { setBundleLoader } from "../shared/extensions/store";
import { extensionUiModule } from "../shared/extensions/uiModule";
import { openNewRun } from "../shared/extensions/newRun";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step } from "../test/runs";
import { settingsDaemon } from "../test/settingsDaemon";
import { closeShell, daemon, follow, openShell, trigger, type World } from "../test/shell";
import { at, click, look, press, settle, shown, type } from "../test/steps";
import { Refusal, refuse } from "../test/workspaceDaemon";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** What the app starts, and the windows that several of its parts open together. */
afterEach(closeShell);

const ship = flow([node("a"), node("b")], ["a.out>b.in"], { name: "ship" });
const defs = [{ id: "a", name: "Writer", node_type: "agent" }, { id: "b", name: "Reader", node_type: "agent" }] as never;
const WORLD: World = { pipelines: { ship }, triggers: [trigger("nightly", "ship")] };
const button = (name: string | RegExp, within_: Element = document.body) => within(within_ as HTMLElement).getByRole("button", { name });
const where = () => [window.location.hash || "/", useEditStore.getState().activeTabId ?? "home"].join(" ");
/** The window that asks before it fires. */
const dialog = () => screen.getByRole("dialog", { name: /^Fire/ });
const toasts = () => look(document.querySelector(".d-toasts")!);

it("fires a trigger by hand, at once or once told that all are paused, and shows its pipeline", async () => {
  const seen: unknown[] = [];
  await openShell("", { ...WORLD, before: (d) => d.on("POST /triggers/nightly/fire", { outcome: "launched", run_id: "r9" }) });
  await click("left-tab-triggers");
  await settle(200);
  const fire = async () => (await click(button("Run now")), await settle(300));
  await fire();
  seen.push([daemon.sent(), where()]);
  await click("topbar-home");
  daemon.say({ type: "triggers_paused", paused: true });
  await settle(200);
  await fire();
  seen.push([look(dialog()), daemon.sent()]);
  await click(button("Cancel", dialog()));
  await settle();
  seen.push([screen.queryByText(/^Fire nightly/) !== null, daemon.sent(), where()]);
  await fire();
  daemon.on("POST /triggers/nightly/fire", refuse("no session left"));
  await click(within(dialog()).getAllByRole("button").at(-1)!);
  await settle(300);
  seen.push([daemon.sent(), where(), toasts()]);
  expect(seen).toEqual([
    [["POST /triggers/nightly/fire"], "#/pipelines/instance/ship ship"],
    [["Fire nightly?‹Fire nightly?›", "[100%] [<maximize2> Expand] [<x> Close]", "Triggers are paused", "[Cancel] [Run now]"], []],
    [false, [], "/ home"],
    [
      ["POST /triggers/nightly/fire"],
      "#/pipelines/instance/ship ship",
      ["<circle-alert> Running trigger now failed: no session left‹Running trigger now failed: no session left› [<x> Dismiss]‹Dismiss›"],
    ],
  ]);
});

it("opens a run launched by a node under the name of its parent, and goes back to that node", async () => {
  const child = runOf({ a: step("running") }, { run_id: "r2", name: "Shop, part one", pipeline_name: "ship", pipeline_id: "ship", node_defs: defs });
  const parent = runOf({ a: step("completed"), b: step("running") }, { name: "The shop", pipeline_name: "ship", pipeline_id: "ship", node_defs: defs });
  await openShell("#/runs/r1/nodes/b", { ...WORLD, runs: { r1: { run: parent, pipeline: ship }, r2: { run: child, pipeline: ship, entry: { parent_run_id: "r1", parent_node_id: "b" } as never } }, before: (d) =>
    d.on("GET /runs/r1/children", { run_id: "r1", nodes: [{ node_id: "b", children: [{ run_id: "r2", pipeline_name: "ship", name: "Shop, part one", status: "running", stalled: false }] }] }) });
  await settle(500);
  const pane = () => [...document.querySelectorAll("[role=tab][aria-selected=true]")].map((t) => t.textContent).join(" ");
  const seen: unknown[] = [[where(), pane()]];
  await click(document.querySelector(".cv-n__runs")!);
  await settle(300);
  seen.push([pane()]);
  await click("orchestration-child-title");
  await settle(500);
  seen.push(look("orchestrator-back-bar"), where());
  await click("orchestrator-back-bar");
  await settle(500);
  seen.push(shown("orchestrator-back-bar"), where(), useEditStore.getState().selection.id, pane());
  // By its link it has no way back to a node.
  await follow("#/runs/r2");
  seen.push(shown("orchestrator-back-bar"));
  expect(seen).toEqual([
    ["#/runs/r1/nodes/b __run__r1", " RunningThe shop Run  I/O"],
    [" RunningThe shop Run  Orchestration1"],
    ["[<arrow-left> The shop Reader]‹Back to The shop · Reader›"],
    "#/runs/r2 __run__r2",
    false,
    "#/runs/r1 __run__r1",
    "b",
    " RunningThe shop Run  Orchestration1",
    false,
  ]);
});

it("shows what is new and the update over anything open, Settings asked first", async () => {
  const seen: unknown[] = [];
  const status = { channel_name: "PDO", installed_version: "2.0.0", core_version: "2.0.0", latest_version: "2.1.0", newer_available: true, checked_at: null, source: "GitHub Releases", source_url: null, source_page_url: null, check_enabled: true, install_method: "homebrew", manual_command: "brew upgrade pdo", supervision: "systemd", reason: "", last_error: null, active_runs: 0, can_apply: true, apply_blocked_reason: null, last_attempt: null };
  const settings = settingsDaemon().settings();
  await openShell("", { ...WORLD, before: (d) => {
    d.on("GET /settings", settings);
    d.on("GET /update", status);
    d.on("GET /update/changelog", { installed_version: "2.0.0", latest_version: "2.1.0", missed_versions: ["2.1.0"], markdown: "## 2.1.0\n\nWhat changed.", fallback_reason: null });
  } });
  const over = () => ["settings-surface", "settings-confirm-close", "changelog-modal", "update-confirm"].filter(shown).join(" + ") || "nothing";
  await click("statusbar-version");
  await settle(300);
  seen.push(["the version", over(), look("changelog-modal")]);
  await closeWindow();
  const change = async (what: string) => {
    await click("open-settings");
    await settle(300);
    if (what.includes("changed")) await type("setting-session-cap", "7");
    await settle();
  };
  for (const [what, open] of [["What's new", "whats-new"], ["What's new, something changed", "whats-new"], ["Update", "update-button"], ["Update, something changed", "update-button"]] as const) {
    await change(what);
    await click(`setting-version-${open}`);
    await settle(300);
    seen.push([what, over()]);
    if (shown("settings-confirm-close")) {
      await click("settings-confirm-keep");
      seen.push(["kept", over()]);
      await click(`setting-version-${open}`);
      await click("settings-confirm-discard");
      await settle(300);
      seen.push(["discarded", over()]);
    }
    await closeWindow();
  }
  seen.push(daemon.sent());
  expect(seen).toEqual([
    [
      "the version",
      "changelog-modal",
      [
        "What's new v2.0.0 → v2.1.0 · 1 behind [100%] [<maximize2> Expand] [<x> Close]",
        "2.1.0",
        "What changed.",
        "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
        "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [<download>Update]‹Update PDO from the app›",
      ],
    ],
    ["What's new", "changelog-modal"],
    ["What's new, something changed", "settings-surface + settings-confirm-close"],
    ["kept", "settings-surface"],
    ["discarded", "changelog-modal"],
    ["Update", "update-confirm"],
    ["Update, something changed", "settings-surface + settings-confirm-close"],
    ["kept", "settings-surface"],
    ["discarded", "update-confirm"],
    [],
  ]);

  async function closeWindow() {
    if (shown("update-confirm")) await click("update-confirm-cancel");
    if (shown("changelog-modal")) await press("Escape");
    await settle(300);
  }
});

it("says why an update cannot start, and leads to where it is done by hand", async () => {
  const status = { channel_name: "PDO", installed_version: "2.0.0", core_version: "2.0.0", latest_version: "2.1.0", newer_available: true, checked_at: null, source: "GitHub Releases", source_url: null, source_page_url: null, check_enabled: true, install_method: "homebrew", manual_command: "brew upgrade pdo", supervision: "systemd", reason: "", last_error: null, active_runs: 0, can_apply: true, apply_blocked_reason: null, last_attempt: null };
  const settings = settingsDaemon().settings();
  await openShell("", { ...WORLD, before: (d) => {
    d.on("GET /settings", settings);
    d.on("GET /update", status);
    d.on("GET /update/changelog", { installed_version: "2.0.0", latest_version: "2.1.0", missed_versions: ["2.1.0"], markdown: "## 2.1.0", fallback_reason: null });
    d.on("POST /update/apply", refuse("brew is not there", 500));
  } });
  const update = async () => {
    await click("statusbar-version");
    await settle(300);
    await click(button(/^Update/, at("changelog-modal")));
    await settle(300);
    await click("update-confirm-ok");
    await settle(500);
  };
  await update();
  const seen: unknown[] = [look("update-waiting")];
  await click("update-waiting-dismiss");
  await settle(300);
  seen.push(shown("update-waiting"));
  await update();
  await click("update-waiting-open-settings");
  await settle(500);
  seen.push([shown("update-waiting"), shown("changelog-modal"), document.querySelector<HTMLElement>("[data-testid=settings-surface] [data-landed]")?.dataset.sectionId]);
  expect(seen).toEqual([
    ["<triangle-alert>", "Update failed", "brew is not there", "[Open the log]‹Settings › General › Version & update› [Close]"],
    false,
    [false, false, "version-update"],
  ]);
});

it("saves, takes back and does again from the keyboard, but on what only reads", async () => {
  // With nothing open, the key is the browser's.
  await openShell("", WORLD);
  const seen: unknown[] = [await press("s", { ctrlKey: true }, document.body)];
  await closeShell();
  const runs = { r1: { run: runOf({ a: step("running") }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: defs }), pipeline: ship } };
  await openShell("#/pipelines/instance/ship", { ...WORLD, runs });
  await settle(1000);
  act(() => useEditStore.getState().updateNode("a", { name: "Drafter" }));
  await settle(1000);
  const name = () => useEditStore.getState().openTabs.find((t) => t.id === "ship")!.pipeline.nodes[0].name;
  for (const [what, key, held] of [["Ctrl+C", "c", { ctrlKey: true }], ["Ctrl+Z", "z", { ctrlKey: true }], ["Ctrl+Shift+Z", "z", { ctrlKey: true, shiftKey: true }], ["S alone", "s", {}], ["Ctrl+S", "s", { ctrlKey: true }]] as const) {
    const left = await press(key, held, document.body);
    await settle(300);
    seen.push([what, left, name(), daemon.sent(), shown("save-version-modal")]);
  }
  if (shown("save-version-cancel")) await click("save-version-cancel");
  await follow("#/runs/r1");
  seen.push([await press("s", { ctrlKey: true }, document.body), daemon.sent()]);
  // Back on the pipeline, one press takes back one change.
  await follow("#/pipelines/instance/ship");
  for (const id of ["a", "b"]) {
    act(() => useEditStore.getState().updateNode(id, { name: `New ${id}` }));
    await settle(1000);
  }
  await press("z", { ctrlKey: true }, document.body);
  seen.push(useEditStore.getState().openTabs.find((t) => t.id === "ship")!.pipeline.nodes.map((n) => n.name));
  expect(seen).toEqual([
    true,
    ["Ctrl+C", true, "Drafter", [], false],
    ["Ctrl+Z", false, "A", [], false],
    ["Ctrl+Shift+Z", false, "Drafter", [], false],
    ["S alone", true, "Drafter", [], false],
    ["Ctrl+S", false, "Drafter", [], true],
    [true, []],
    ["New a", "B"],
  ]);
});

it("leads from what is on screen to its form, its settings and its report", async () => {
  const settings = settingsDaemon().settings();
  const runs = { r1: { run: runOf({ a: step("completed") }, { name: "Shop, part one", status: "completed", pipeline_name: "ship", pipeline_id: "ship", node_defs: defs }), pipeline: ship } };
  await openShell("#/runs/r1", { ...WORLD, runs, projects: [{ id: "p1", name: "Bank", members: [] }] as never, before: (d) => d.on("GET /settings", settings) });
  const seen: unknown[] = [];
  // The previews of the lists show what the person has.
  await click("open-settings");
  await click("settings-category-appearance");
  await settle(500);
  seen.push([...document.querySelectorAll(".set-preview")].flatMap((preview) => preview.textContent!.match(/Your most recent run · ship|nightly/)?.[0] ?? []));
  await click("settings-category-diagnostics");
  await settle(300);
  await click("settings-report-bug");
  await settle(500);
  seen.push([...at("bug-report").querySelectorAll("input, select, textarea, button")].map((el) => (el as HTMLInputElement).value || el.textContent).filter((v) => /r1|ship/.test(v!)));
  await press("Escape");
  await settle(300);
  await click("topbar-home");
  await settle(300);
  await click("left-tab-triggers");
  await click(document.querySelector('main [title="nightly"]')!);
  await settle(300);
  await click(button("Edit trigger", document.querySelector("#right")!));
  await settle(500);
  const form = () => screen.getAllByRole("dialog").at(-1)!;
  seen.push([form().getAttribute("aria-label"), (within(form()).getAllByRole("textbox")[0] as HTMLInputElement).value]);
  await press("Escape");
  await settle(300);
  // The same from its row.
  await click(button(/^Edit/, at("trigger-row")));
  await settle(500);
  seen.push(form().getAttribute("aria-label"));
  await press("Escape");
  await settle(300);
  await click("topbar-new-run");
  await settle(500);
  await click("new-run-manage-staging-profiles");
  await settle(500);
  seen.push([shown("settings-surface"), document.querySelector<HTMLElement>("[data-testid=settings-surface] [data-landed]")?.dataset.sectionId ?? null]);
  expect(seen).toEqual([["Your most recent run · ship", "Your most recent run · ship", "nightly"], ["r1 · ship", "ship"], ["Edit Trigger", "nightly"], "Edit Trigger", [true, "staging-profiles"]]);
});

it("leads from the changelog and from a Run's manager to their settings, and from Settings to the whole tour", async () => {
  // One of the three tours is behind: the whole one is not.
  markTourDone(TOUR_CATALOG[0].id, new Date("2026-12-20T12:00:00Z"));
  const runs = { r1: { run: runOf({ a: step("completed") }, { status: "completed", pipeline_name: "ship", pipeline_id: "ship", node_defs: defs }), pipeline: ship } };
  await openShell("", { ...WORLD, runs, projects: [{ id: "p1", name: "Bank", members: [] }] as never, before: (d) => d.on("GET /update/changelog", { installed_version: "1.0.0", latest_version: "1.1.0", missed_versions: ["1.1.0"], markdown: "## 1.1.0", fallback_reason: null }) });
  await press("Escape");
  await click("statusbar-version");
  await settle(300);
  await click("changelog-open-settings");
  await settle(500);
  const lit = () => document.querySelector<HTMLElement>("[data-testid=settings-surface] [data-landed]")?.dataset.sectionId ?? null;
  const seen: unknown[] = [[shown("changelog-modal"), shown("settings-surface"), lit()]];
  await press("Escape");
  await settle(300);
  await follow("#/runs/r1");
  await click("info-tab-manager");
  await settle(300);
  await click("manager-enable-settings");
  await settle(500);
  seen.push([shown("settings-surface"), lit()]);
  await click("settings-category-general");
  await settle(300);
  seen.push(look("settings-tutorials")!.slice(0, 2));
  await type("settings-search", "zzz");
  await settle(300);
  seen.push(shown("settings-tutorials"));
  await type("settings-search", "");
  await settle(300);
  await click("settings-category-projects");
  await settle(300);
  seen.push(look("settings-surface")!.filter((line) => line.includes("Bank")));
  await click("settings-category-general");
  await settle(300);
  seen.push(look("tutorials-reset"));
  await click("tutorials-reset");
  seen.push(look("settings-tutorials")!.some((line) => line.includes("Completed")));
  await click("tutorials-start-full");
  await settle(500);
  seen.push([shown("settings-surface"), look("tour-intro-card")?.[0] ?? null]);
  expect(seen).toEqual([[false, true, "version-update"], [true, "pipeline-manager"], [
    "Full tour ~16 min [<play>Start]",
    "Overview‹Canvas, panels, nodes, edges, Triggers. No agent needed. 18 steps.› ~4 min <check: Overview completed>‹Completed Dec 20› [Replay]",
  ], false, [
    "[on <briefcase> Bank 0‹0 repos›]‹Bank› [<plus> New project]",
    "Bank‹Bank› [<pencil> Rename project] 0 runs [<sliders-horizontal>Edit]‹Agent, skills, worktree provisioning and extension settings of this project› [<trash2> Delete Bank]",
  ], ["[Reset]‹Forget the checkmarks and the welcome prompt of this browser›"], false, [false, "<play> Overview ~4 min · 18 steps"]]);
});

it("leads from a file refused for its text to the line of the document", async () => {
  await openShell("#/runs/r1", { ...WORLD, runs: { r1: { run: runOf({ a: step("completed") }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: defs }), pipeline: ship } }, before: (d) => d.on("PUT /pipelines/ship", new Refusal(422, { message: "bad indentation", line: 3 })) });
  // The document refused is not the first of the tabs.
  await follow("#/pipelines/instance/ship");
  daemon.down(true);
  act(() => useEditStore.getState().updateNode("a", { name: "Drafter" }));
  await act(async () => void (await useEditStore.getState().save("ship")));
  await settle(300);
  const seen: unknown[] = [look(screen.getAllByRole("dialog").at(-1)!)];
  await click("save-error-dismiss");
  await settle(300);
  seen.push(shown("save-error-modal"));
  await act(async () => void (await useEditStore.getState().save("ship")));
  await settle(300);
  await click("save-error-view-yaml");
  await settle(300);
  seen.push(look("pipeline-info-panel")!.slice(0, 1), [...document.querySelectorAll<HTMLElement>("[data-line]")].filter((l) => l.className.includes("bg-st-failed")).map((l) => l.dataset.line));
  expect(seen).toEqual([
    ["<circle-x>", "Save failed‹Save failed›", "[100%] [<maximize2> Expand] [<x> Close]", "line 3: bad indentation", "[Close] [View YAML]"],
    false,
    ["[<info>Info]‹Info› [<history>Versions]‹Versions› [on <file-code>YAML]‹YAML›"],
    ["3"],
  ]);
});

it("lets an extension open a run, its own page giving way, and tells it which pipelines exist", async () => {
  const runs = { r1: { run: runOf({ a: step("running") }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: defs }), pipeline: ship } };
  const Page = () => <p>{["ship", "Nightly build", "gone"].map((name) => `${name}: ${extensionUiModule.usePipelineKnown(name)}`).join(", ")}</p>;
  setBundleLoader(async () => ({ Page, go: (_: unknown, host: { open: (link: string) => void }) => host.open("#/runs/r1") }));
  const contributions = [{ location: "topbar/end", id: "home", label: "Board", type: "page", component: "Page" }, { location: "topbar/end", id: "go", label: "Go", type: "action", command: "demo.go" }];
  await openShell("", { ...WORLD, pipelines: { ship, p2: { ...ship, name: "Nightly build" } }, runs, before: (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [{ id: "demo.go", title: "Go", export: "go" }], locations: [], contributions } }]) });
  await settle(300);
  await click(button("Board"));
  await settle(300);
  const seen: unknown[] = [where(), look("extension-page")];
  await click(button("Go"));
  await settle(500);
  seen.push(where(), shown("extension-page"));
  expect(seen).toEqual(["#/ext/demo/topbar/end home", ["BBoard", "[<x> Close Board]", "ship: true, Nightly build: true, gone: false"], "#/runs/r1 __run__r1", false]);
});

it("opens a new run from the bar, and helps with the pipeline on screen", async () => {
  const seen: unknown[] = [];
  const settings = settingsDaemon().settings();
  const world: World = { ...WORLD, before: (d) => d.on("GET /settings", settings) };
  await openShell("#/pipelines/instance/ship", world);
  await click("toolbar-info");
  const panel = () => [at("toolbar-info").getAttribute("aria-pressed"), look("pipeline-info-panel")?.[0] ?? null];
  seen.push(panel());
  await click("info-tab-yaml");
  seen.push(panel());
  await click("toolbar-info");
  seen.push(panel());
  await click("toolbar-assistant");
  await settle(300);
  seen.push([(at("support-agent-question") as HTMLTextAreaElement).value, document.activeElement === at("support-agent-question"), panel()]);
  await closeShell();
  await openShell("#/pipelines/instance/ship", world);
  await press("Escape");
  // An extension hands over a name; it does not touch the form already open.
  const asked: boolean[] = [];
  const name = () => (within(screen.getByRole("dialog", { name: /New Run/ })).getAllByRole("textbox")[0] as HTMLInputElement).value;
  act(() => void asked.push(openNewRun({ name: "From the board", extension: "demo" })));
  await settle(500);
  seen.push(name());
  act(() => void asked.push(openNewRun({ name: "Another" })));
  await settle(500);
  seen.push(name(), asked);
  await press("Escape");
  await settle(300);
  act(() => void asked.push(openNewRun({ name: "Later" })));
  await settle(500);
  seen.push(name());
  await press("Escape");
  await settle(300);
  await click("topbar-new-run");
  await settle(500);
  seen.push(look(screen.getAllByRole("dialog").at(-1)!)!.slice(0, 6));
  expect(seen).toEqual([
    ["true", "[on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›"],
    ["true", "[<info>Info]‹Info› [<history>Versions]‹Versions› [on <file-code>YAML]‹YAML›"],
    ["false", null],
    ["/pipeline-doctor source pipeline : ship question : ", true, ["false", null]],
    "From the board",
    "From the board",
    [true, false, true],
    "Later",
    [
      "New Run‹New Run›",
      "[on <play> Run] [<calendar-clock> Trigger]",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "Name",
      "{off Auto-named: (Auto-named)}",
    ],
  ]);
});
