import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { useLandedNode } from "../run/store/landedNode";
import { useNodeLinkFocus } from "../run/store/nodeLinkFocus";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { currentLocation } from "../shared/http/signIn";
import { registerTransientOverlay } from "../lib/overlays";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step } from "../test/runs";
import { back, closeShell, daemon, follow, openShell, trigger, typed, type World } from "../test/shell";
import { at, click, look, settle, shown } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The links toward a Run, a node, a pipeline, a page or a tab of Stats, and the address of what is on screen. */

beforeEach(() => void useNodeLinkFocus.setState({ request: null }));
afterEach(closeShell);

const ship = flow([node("a"), node("b"), node("c")], ["a.out>b.in", "b.out>c.in"], { name: "ship" });
const run = (id: string, states: Record<string, NodeStatus>, over: object = {}) => ({
  run: runOf(Object.fromEntries(Object.entries(states).map(([n, status]) => [n, step(status)])), { run_id: id, pipeline_name: "ship", pipeline_id: "ship", node_defs: ["a", "b", "c"].map((n) => ({ id: n, name: n.toUpperCase(), node_type: "agent", interactive: false })) as never, ...over }),
  pipeline: ship,
});
const WORLD: World = {
  pipelines: { ship, "deploy eu": flow([node("d")], [], { name: "deploy eu" }) },
  runs: { r1: { ...run("r1", { a: "completed", b: "running" }), entry: { triggered_by: "nightly" } }, r2: run("r2", { a: "completed" }, { status: "completed", name: "Yesterday" }) },
  triggers: [trigger("nightly", "ship")],
};
/** A row of the list on the left, by the name it bears. */
const row = (name: string) => document.querySelector(`main [title="${name}"]`)!;
/** Where the page is: the address, the tab in front, what is selected in it, the row lit in the list, what covers it, what it says. */
function here() {
  const s = useEditStore.getState();
  const lit = [...document.querySelectorAll("main [aria-current=true], main [data-testid=trigger-row][data-selected=true]")].map((el) => [...el.querySelectorAll("[title]")].map((t) => t.getAttribute("title")!).find((t) => !/[\n:]|trigger$/.test(t)));
  const over = ["settings-surface", "stats-modal", "marketplace-surface"].filter(shown);
  return [
    window.location.hash || "/",
    s.activeTabId ?? "home",
    s.selection.kind === "none" ? "-" : `${s.selection.kind} ${s.selection.id}`,
    lit.join(" ") || "-",
    ...over,
    ...(look(document.querySelector(".d-toasts")!) ?? []),
  ].join(" | ");
}

it("opens a run from its address, on the node that waits for somebody, else one that failed, else one that works", async () => {
  const seen: unknown[] = [];
  for (const states of [
    { a: "failed", b: "running", c: "awaiting_user" },
    { a: "running", b: "failed" },
    { a: "completed", b: "running" },
    { a: "completed", b: "completed" },
  ] as Record<string, NodeStatus>[]) {
    await openShell("#/runs/r1", { ...WORLD, runs: { r1: run("r1", states) } });
    // Landed there by itself, which the others are told, and the chat view follows.
    seen.push([Object.values(states).join(" "), here(), useLandedNode.getState().landed]);
    await closeShell();
  }
  expect(seen).toEqual([
    ["failed running awaiting_user", "#/runs/r1 | __run__r1 | node c | r1", { r1: "c" }],
    ["running failed", "#/runs/r1 | __run__r1 | node b | r1", { r1: "b" }],
    ["completed running", "#/runs/r1 | __run__r1 | node b | r1", { r1: "b" }],
    ["completed completed", "#/runs/r1 | __run__r1 | - | r1", {}],
  ]);
});

it("follows a link to a run, to a node of it and to a lap of that node", async () => {
  await openShell("", WORLD);
  const seen: unknown[] = [["the home", here()]];
  const go = async (hash: string) => {
    await follow(hash);
    const { request } = useNodeLinkFocus.getState();
    seen.push([hash, here(), request && `${request.runId} ${request.nodeId} lap ${request.iter}`]);
  };
  await go("#/runs/r1");
  await go("#/runs/r1/nodes/a");
  await go("#/runs/r1/nodes/a/iter/2");
  await go("#/runs/r1/nodes/c");
  await go("#/runs/r1/nodes/nowhere");
  await go("#/runs/r2");
  expect(seen).toEqual([
    ["the home", "/ | home | - | -"],
    ["#/runs/r1", "#/runs/r1 | __run__r1 | node b | r1", null],
    ["#/runs/r1/nodes/a", "#/runs/r1/nodes/a | __run__r1 | node a | r1", "r1 a lap null"],
    ["#/runs/r1/nodes/a/iter/2", "#/runs/r1/nodes/a/iter/2 | __run__r1 | node a | r1", "r1 a lap 2"],
    ["#/runs/r1/nodes/c", "#/runs/r1/nodes/c | __run__r1 | node c | r1", "r1 c lap null"],
    ["#/runs/r1/nodes/nowhere", "#/runs/r1/nodes/nowhere | __run__r1 | node b | r1", "r1 c lap null"],
    ["#/runs/r2", "#/runs/r2 | __run__r2 | - | Yesterday", "r1 c lap null"],
  ]);
});

it("says that a link leads nowhere, and stays where it was", async () => {
  const bare = { id: "bare", name: "Bare", version: "1.0.0", ui: { bundle_url: "/ext/bare/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [] } };
  setBundleLoader(async () => ({}));
  await openShell("#/runs/r1/nodes/a", { ...WORLD, before: (d) => d.on("GET /ext", [bare]) });
  const seen: unknown[] = [["before", here()]];
  daemon.on("GET /runs/busy", refuse("the disk is full", 500));
  for (const hash of ["#/runs/gone", "#/runs/busy", "#/pipelines/gone", "#/pipelines/instance/gone", "#/ext/gone/stats/tab", "#/ext/bare/stats/tab", "#/ext/gone/topbar/start"]) {
    await typed(hash);
    seen.push([hash, here()]);
    for (const close of document.querySelectorAll('[aria-label="Dismiss"]')) fireEvent.click(close);
    await settle(500);
    await follow("#/runs/r1/nodes/a");
  }
  // Followed from the node's own address, that one comes back, not the Run's.
  await follow("#/pipelines/gone");
  expect(here()).toMatch(/^#\/runs\/r1\/nodes\/a \| __run__r1 \| node a \| r1 \| <triangle-alert> Pipeline not found/);
  for (const close of document.querySelectorAll('[aria-label="Dismiss"]')) fireEvent.click(close);
  await settle(500);
  // What was asked for is not there, or the daemon could not say.
  const said: unknown[] = [];
  for (const [hash, read] of [["#/pages/gone", null], ["#/pages/gone", "GET /pages"], ["#/pipelines/gone", "GET /pipelines"]] as const) {
    if (read) daemon.on(read, refuse("the disk is full", 500));
    await typed(hash);
    said.push([hash, look(document.querySelector(".d-toasts")!)!.map((line) => line.replace(/‹.*/, ""))]);
    for (const close of document.querySelectorAll('[aria-label="Dismiss"]')) fireEvent.click(close);
    await settle(500);
  }
  expect(said).toEqual([
    ["#/pages/gone", ["<circle-alert> Page “gone” is not mounted: this link can't be opened."]],
    ["#/pages/gone", ["<circle-alert> Page “gone” can't be opened: the disk is full"]],
    ["#/pipelines/gone", ["<triangle-alert> Pipeline can't be opened: “gone”: the disk is full"]],
  ]);
  expect(seen).toEqual([
    ["before", "#/runs/r1/nodes/a | __run__r1 | node a | r1"],
    [
      "#/runs/gone",
      "#/runs/r1 | __run__r1 | node a | r1 | <circle-alert> Run “gone” not found: this link can't be opened.‹Run “gone” not found: this link can't be opened.› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/runs/busy",
      "#/runs/r1 | __run__r1 | node a | r1 | <circle-alert> Run “busy” can't be opened: the disk is full‹Run “busy” can't be opened: the disk is full› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/pipelines/gone",
      "#/runs/r1 | __run__r1 | node a | r1 | <triangle-alert> Pipeline not found: “gone” no longer exists: it was renamed or deleted.‹Pipeline not found: “gone” no longer exists: it was renamed or deleted.› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/pipelines/instance/gone",
      "/ | home | - | - | <circle-alert> Pipeline “gone” (instance) not found: this link can't be opened.‹Pipeline “gone” (instance) not found: this link can't be opened.› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/ext/gone/stats/tab",
      "#/runs/r1 | __run__r1 | node a | r1 | <circle-alert> Extension “gone” is not installed: this link can't be opened.‹Extension “gone” is not installed: this link can't be opened.› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/ext/bare/stats/tab",
      "#/runs/r1 | __run__r1 | node a | r1 | <circle-alert> The extension Bare has no Stats tab for this link: it can't be opened.‹The extension Bare has no Stats tab for this link: it can't be opened.› [<x> Dismiss]‹Dismiss›",
    ],
    [
      "#/ext/gone/topbar/start",
      "#/runs/r1 | __run__r1 | node a | r1 | <circle-alert> Extension “gone” is not installed: this link can't be opened.‹Extension “gone” is not installed: this link can't be opened.› [<x> Dismiss]‹Dismiss›",
    ],
  ]);
});

it("opens a pipeline by its name or its id, on what it is, and leads back to the screen left", async () => {
  await openShell("#/runs/r1/nodes/a", WORLD);
  const seen: unknown[] = [];
  const go = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, here(), look("pipeline-link-back"), look("pipeline-info-panel")?.[0].match(/on <[^>]+>(\w+)/)?.[1] ?? "no info"]));
  await go("by its name", follow("#/pipelines/ship"));
  await go("the button back", click("pipeline-link-back"));
  await go("a name with a space", follow("#/pipelines/deploy%20eu"));
  await go("the browser's back", back());
  await go("by its id", follow("#/pipelines/instance/ship"));
  await go("back again", back());
  expect(seen).toEqual([
    ["by its name", "#/pipelines/instance/ship | ship | - | -", ["[<arrow-left>Back]"], "Info"],
    ["the button back", "#/runs/r1/nodes/a | __run__r1 | node a | r1", null, "no info"],
    ["a name with a space", "#/pipelines/instance/deploy%20eu | deploy eu | - | -", ["[<arrow-left>Back]"], "Info"],
    ["the browser's back", "#/runs/r1/nodes/a | __run__r1 | node a | r1", null, "no info"],
    ["by its id", "#/pipelines/instance/ship | ship | - | -", null, "no info"],
    ["back again", "#/runs/r1/nodes/a | __run__r1 | node a | r1", null, "no info"],
  ]);
});

it("writes the address of what is opened, one step back each, down to the home", async () => {
  await openShell("", WORLD);
  const seen: unknown[] = [];
  const go = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, here()]));
  await go("a run of the list", click(row("r1")));
  // A session lost while the bar says nothing comes back to what is on screen.
  const hash = window.location.hash;
  window.history.replaceState(null, "", "/");
  expect(currentLocation()).toBe("/#/runs/r1");
  window.history.replaceState(null, "", hash);
  await go("another", click(row("Yesterday")));
  await go("a trigger", click("left-tab-triggers").then(() => settle(100)).then(() => click(row("nightly"))));
  for (const what of ["back", "back", "back"]) await go(what, back());
  await go("forward", (async () => (window.history.forward(), settle(100)))());
  await go("Home", click(document.querySelector('[aria-label="Home"]')!));
  // What was open stays in the strip.
  expect(look("tab-list")!.join(" ")).toContain("Yesterday");
  // And comes back from there whole, its panel with it.
  await click(at("tab-list").querySelector("[role=tab]")!);
  await settle(500);
  expect(look(document.querySelector("#right")!)!.join(" ")).toContain("B · b");
  await click("topbar-home");
  await settle(300);
  await click("left-tab-runs");
  await go("the trigger of a run", click("run-trigger-badge"));
  expect(seen).toEqual([
    ["a run of the list", "#/runs/r1 | __run__r1 | node b | r1"],
    ["another", "#/runs/r2 | __run__r2 | - | Yesterday"],
    ["a trigger", "#/pipelines/instance/ship | ship | - | nightly"],
    ["back", "#/runs/r2 | __run__r2 | - | -"],
    ["back", "#/runs/r1 | __run__r1 | node b | -"],
    ["back", "/ | home | - | -"],
    ["forward", "#/runs/r1 | __run__r1 | node b | -"],
    ["Home", "/ | home | - | -"],
    ["the trigger of a run", "#/pipelines/instance/ship | ship | - | nightly"],
  ]);
});

it("opens a tab of Stats an extension adds, over the screen it was followed from", async () => {
  setBundleLoader(async () => ({ Panel: ({ context }: { context: { path?: string } }) => <p data-testid="panel">{`the panel at ${context.path}`}</p> }));
  const ext = { id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "stats/tab", id: "panel", label: "Panel", type: "tab", component: "Panel" }] } };
  const world: World = { ...WORLD, before: (d) => d.on("GET /ext", [ext]) };
  await openShell("#/ext/demo/stats/tab/loans/7", world);
  const seen: unknown[] = [["from the address", here(), look("panel")]];
  await closeShell();
  setBundleLoader(async () => ({ Panel: ({ context }: { context: { path?: string } }) => <p data-testid="panel">{`the panel at ${context.path}`}</p> }));
  await openShell("#/runs/r1/nodes/a", world);
  let menu = "open";
  const forget = registerTransientOverlay(() => (menu = "closed"));
  await follow("#/ext/demo/stats/tab");
  forget();
  seen.push(["from a node", here(), look("panel"), `a menu that was open: ${menu}`]);
  await click("open-stats");
  await typed("#/ext/demo/stats/tab/loans");
  seen.push(["written in the address bar", here().replace(/^\S+/, ""), look("panel")]);
  await typed("#/ext/demo/stats/tab/9");
  seen.push(["another, over Stats already open", look("panel")]);
  await follow("#/runs/r2");
  seen.push(["a run followed from there", here(), shown("panel")]);
  expect(seen).toEqual([
    ["from the address", "/ | home | - | - | stats-modal", ["the panel at loans/7"]],
    ["from a node", "#/runs/r1/nodes/a | __run__r1 | node a | r1 | stats-modal", ["the panel at"], "a menu that was open: closed"],
    ["written in the address bar", " | __run__r1 | node a | r1 | stats-modal", ["the panel at loans"]],
    ["another, over Stats already open", ["the panel at 9"]],
    ["a run followed from there", "#/runs/r2 | __run__r2 | - | Yesterday", false],
  ]);
});

/** Leaves the tab « Loans » of Stats, opened over `address`, for a pipeline. */
const leaveStats = async (address: string, how: "followed" | "by the browser") => {
  const ext = { id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "stats/tab", id: "panel", label: "Loans", type: "tab", component: "Panel" }] } };
  await closeShell();
  setBundleLoader(async () => ({ Panel: ({ context }: { context: { path?: string } }) => <p data-testid="panel">{`the panel at ${context.path}`}</p> }));
  await openShell(address, { ...WORLD, before: (d) => d.on("GET /ext", [ext]) });
  await follow("#/ext/demo/stats/tab/loans");
  if (how === "followed") await follow("#/pipelines/ship");
  else {
    window.location.hash = "#/pipelines/ship";
    await settle(500);
  }
  return [here(), look("pipeline-link-back")];
};
it("goes back to the tab of Stats it left for a pipeline", async () => {
  const seen: unknown[] = [];
  const say = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(500), seen.push([what, here(), look("panel")]));
  for (const [address, how] of [["#/runs/r1/nodes/a", "followed"], ["", "followed"], ["#/runs/r1/nodes/a", "by the browser"]] as const) {
    seen.push([`${address || "the home"}, ${how}`, ...(await leaveStats(address, how))]);
    await say("the button back", click("pipeline-link-back"));
  }
  await leaveStats("#/runs/r1", "followed");
  await say("the browser's back", back());
  expect(seen).toEqual([
    ["#/runs/r1/nodes/a, followed", "#/pipelines/instance/ship | ship | - | -", ["[<arrow-left>Back to Loans]"]],
    ["the button back", "#/runs/r1/nodes/a | __run__r1 | node a | r1 | stats-modal", ["the panel at loans"]],
    ["the home, followed", "#/pipelines/instance/ship | ship | - | -", ["[<arrow-left>Back to Loans]"]],
    ["the button back", "/ | home | - | - | stats-modal", ["the panel at loans"]],
    ["#/runs/r1/nodes/a, by the browser", "#/pipelines/instance/ship | ship | - | -", ["[<arrow-left>Back to Loans]"]],
    ["the button back", "#/runs/r1/nodes/a | __run__r1 | node a | r1 | stats-modal", ["the panel at loans"]],
    ["the browser's back", "#/runs/r1 | __run__r1 | node b | r1 | stats-modal", ["the panel at loans"]],
  ]);
});

it("forgets the tab of Stats it left once something else was chosen", async () => {
  const seen: unknown[] = [];
  const say = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(500), seen.push([what, here(), look("panel")]));
  for (const how of ["followed", "by the browser"] as const) {
    await leaveStats("#/runs/r1/nodes/a", how);
    await click("topbar-home");
    // Back where Stats was left from: only what was chosen in between made it forget.
    await say(`${how}, home then the same node`, follow("#/runs/r1/nodes/a"));
    await leaveStats("#/runs/r1/nodes/a", how);
    await say(`${how}, another link`, follow("#/runs/r2"));
  }
  expect(seen).toEqual([
    ["followed, home then the same node", "#/runs/r1/nodes/a | __run__r1 | node a | r1", null],
    ["followed, another link", "#/runs/r2 | __run__r2 | - | Yesterday", null],
    ["by the browser, home then the same node", "#/runs/r1/nodes/a | __run__r1 | node a | r1", null],
    ["by the browser, another link", "#/runs/r2 | __run__r2 | - | Yesterday", null],
  ]);
});

it("follows a link written in a text, the window that held it giving way", async () => {
  const markdown = "[the run](#/runs/r2) [its node](#/runs/r1/nodes/a) [the pipeline](#/pipelines/ship)";
  await openShell("#/runs/r1", { ...WORLD, before: (d) => {
    d.on("GET /update", { channel_name: "PDO", installed_version: "2.0.0", core_version: "2.0.0", latest_version: "2.1.0", newer_available: true, check_enabled: true, install_method: "homebrew", can_apply: true, active_runs: 0 });
    d.on("GET /update/changelog", { installed_version: "2.0.0", latest_version: "2.1.0", missed_versions: ["2.1.0"], markdown, fallback_reason: null });
  } });
  const seen: unknown[] = [];
  for (const name of ["the run", "its node", "the pipeline", "the pipeline"]) {
    await click("statusbar-version");
    await settle(500);
    await click(screen.getByRole("link", { name }));
    await settle(500);
    seen.push([name, here(), shown("changelog-modal")]);
  }
  // The same link twice in a row, something else picked in between.
  await follow("#/runs/r2");
  useEditStore.getState().setActiveTab("ship");
  await settle();
  await follow("#/runs/r2");
  seen.push(["twice", here()]);
  expect(seen).toEqual([
    ["the run", "#/runs/r2 | __run__r2 | - | Yesterday", false],
    ["its node", "#/runs/r1/nodes/a | __run__r1 | node a | r1", false],
    ["the pipeline", "#/pipelines/instance/ship | ship | - | -", false],
    ["the pipeline", "#/pipelines/instance/ship | ship | - | -", false],
    ["twice", "#/runs/r2 | __run__r2 | - | Yesterday"],
  ]);
});

it("keeps the panel of the node that mounted the page shown, unless the page has a guide", async () => {
  const mount = (name: string, over: object = {}) => ({ name, title: name, root: `/pages/${name}/`, directory: "/srv", run_id: "r1", node_id: "b", guide: null, owner: null, project_id: null, created_at: "2026-12-23T09:00:00Z", ...over });
  await openShell("#/runs/r1/nodes/a", { ...WORLD, before: (d) => d.on("GET /pages", [mount("plain"), mount("guided", { guide: [{ title: "Start", text: "Read this first", link: "#top" }] }), mount("of-another", { run_id: "r2" })]) });
  const seen: unknown[] = [];
  for (const name of ["guided", "of-another", "plain"]) {
    await typed(`#/pages/${name}`);
    const right = document.getElementById("right")!;
    seen.push([name, here(), document.body.textContent!.includes("Read this first"), right.dataset.collapsed === "true" ? "folded" : (look(right)!.find((line) => / · .›/.test(line)) ?? "the guide")]);
  }
  expect(seen).toEqual([
    ["guided", "#/pages/guided | __run__r1 | node a | -", true, "the guide"],
    ["of-another", "#/pages/of-another | __run__r1 | node a | -", false, "folded"],
    ["plain", "#/pages/plain | __run__r1 | node b | -", false, "B‹B · b›"],
  ]);
});

it("follows the guide of a page to what each line speaks of", async () => {
  const guide = [["the run", "#/runs/r2"], ["a lap", "#/runs/r1/nodes/a/iter/2"], ["a node", "#/runs/r1/nodes/b"], ["a part of the page", "#top"]].map(([title, link]) => ({ title, text: `About ${title}`, link }));
  const page = { name: "design", title: "design", root: "/pages/design/", directory: "/srv", run_id: "r1", node_id: "a", guide, owner: null, project_id: null, created_at: "2026-12-23T09:00:00Z" };
  await openShell("#/runs/r1", { ...WORLD, before: (d) => d.on("GET /pages", [page]) });
  const seen: unknown[] = [];
  for (const [i, { title }] of guide.slice(0, 3).entries()) {
    await typed("#/pages/design");
    if (seen.length === 0) seen.push(look("guide-panel"));
    useNodeLinkFocus.setState({ request: null });
    await click(`guide-link-${i}`);
    await settle(500);
    const { request } = useNodeLinkFocus.getState();
    seen.push([title, here(), request && [request.nodeId, request.iter]]);
  }
  expect(seen).toEqual([
    [
      "<book-open> Reading guide 4 [<panel-right-close> Fold the guide]",
      "<bot> a r1‹Mounted by the agent of node a of « r1 »›",
      "1",
      "the run About the run [<external-link> Run · Yesterday]‹Open: #/runs/r2›",
      "2",
      "a lap About a lap [<external-link> Run · r1 › a]‹Open: #/runs/r1/nodes/a/iter/2›",
      "3",
      "a node About a node [<external-link> Run · r1 › b]‹Open: #/runs/r1/nodes/b›",
      "4",
      "a part of the page About a part of the page [<hash> #top]‹Show in the page: #top›",
    ],
    ["the run", "#/runs/r2 | __run__r2 | - | Yesterday", null],
    ["a lap", "#/runs/r1 | __run__r1 | node a | r1", ["a", 2]],
    ["a node", "#/runs/r1 | __run__r1 | node b | r1", ["b", null]],
  ]);
});

it("goes by itself to the first node that begins, then stays where it is", async () => {
  const runs = { ...WORLD.runs!, r1: run("r1", { a: "pending", b: "pending" }) };
  await openShell("#/runs/r1", { ...WORLD, runs });
  const seen: unknown[] = [["nothing begun", here(), useLandedNode.getState().landed]];
  const live = async (what: string, a: NodeStatus, b: NodeStatus) => {
    runs.r1 = run("r1", { a, b });
    daemon.say({ type: "event", event: { kind: "node_started", run_id: "r1" } });
    await settle(2000);
    // Chosen by the app, not by a person: the presence of the others says so.
    seen.push([what, here(), useLandedNode.getState().landed]);
  };
  await live("the first begins", "running", "pending");
  await live("the second", "completed", "running");
  await live("the end", "completed", "completed");
  // Its panel closed by a person: only a node at work opens another, not one that fails.
  act(() => useEditStore.getState().setSelection({ kind: "none", id: null }));
  await live("closed, and one fails", "completed", "failed");
  await live("one begins again", "running", "failed");
  expect(seen).toEqual([
    ["nothing begun", "#/runs/r1 | __run__r1 | - | r1", {  }],
    ["the first begins", "#/runs/r1 | __run__r1 | node a | r1", { r1: "a" }],
    ["the second", "#/runs/r1 | __run__r1 | node a | r1", { r1: "a" }],
    ["the end", "#/runs/r1 | __run__r1 | node a | r1", { r1: "a" }],
    ["closed, and one fails", "#/runs/r1 | __run__r1 | - | r1", {  }],
    ["one begins again", "#/runs/r1 | __run__r1 | node a | r1", { r1: "a" }],
  ]);
});

it("has a list of Runs, of triggers and of pipelines, each saying when it is empty", async () => {
  await openShell("", {});
  const seen: unknown[] = [];
  for (const id of ["left-tab-runs", "left-tab-triggers", "left-tab-library"]) {
    await click(id);
    await settle(300);
    seen.push(look(document.querySelector(".lp-pane")!));
  }
  expect(seen).toEqual([
    [
      "[on <play> Runs] [<calendar-clock> Triggers] [<workflow> Pipelines]",
      "Runs‹Runs›",
      "[<search> Search runs] [<plus> New run] [<panel-left-close> Collapse the Runs list]",
      "<play> No runs [<plus>New run]",
    ],
    [
      "[<play> Runs] [on <calendar-clock> Triggers] [<workflow> Pipelines]",
      "Triggers‹Triggers›",
      "[<pause> Pause all triggers] [<plus> New trigger] [<panel-left-close> Collapse the Triggers list]",
      "<calendar-clock> No triggers [<plus>New trigger]",
    ],
    [
      "[<play> Runs] [<calendar-clock> Triggers] [on <workflow> Pipelines]",
      "Pipelines‹Pipelines›",
      "[<file-up> Import a workflow] [<plus> New pipeline] [<panel-left-close> Collapse the Pipelines list]",
      "<workflow> No pipelines [<plus>New pipeline]",
      "[<layout-template>Set up starter pipelines…]",
    ],
  ]);
});

it("opens a mounted page in the centre, by its address", async () => {
  const mount = { name: "design", title: "Design", root: "/pages/design/", run_id: null, node_id: null, guide: null, mounted_at: "2026-12-23T09:00:00Z" };
  await openShell("#/runs/r1/nodes/a", { ...WORLD, before: (d) => d.on("GET /pages", [mount]) });
  await typed("#/pages/design");
  const seen = [here(), look(document.querySelector("[data-testid^=page-tab]")!)];
  await click(document.querySelector('[aria-label="Home"]')!);
  await settle(300);
  seen.push(here());
  // One nobody mounted.
  await typed("#/pages/gone");
  seen.push(here());
  expect(seen).toEqual([
    "#/pages/design | __run__r1 | node a | -",
    ["[on <book-open> design <x>‹Close›]‹/pages/design/›"],
    "/ | home | - | -",
    "/ | home | - | - | <circle-alert> Page “gone” is not mounted: this link can't be opened.‹Page “gone” is not mounted: this link can't be opened.› [<x> Dismiss]‹Dismiss›",
  ]);
});
