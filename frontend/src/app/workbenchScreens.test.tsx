import { act, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { flow, node } from "../test/pipelineDoc";
import { hint } from "../test/hands";
import { runOf, step } from "../test/runs";
import { back, closeShell, daemon, follow, listed, openShell, trigger, typed, type World } from "../test/shell";
import { at, click, look, press, settle, shown } from "../test/steps";
import { held } from "../test/workspaceDaemon";
import { anExtension, at as place } from "../test/extension";
import type { DecorationProps } from "../shared/extensions/contract";
import { setBundleLoader } from "../shared/extensions/store";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The workbench: what the centre shows, a Run that is put away, the chat view, and what the page reads. */
afterEach(closeShell);

const ship = flow([node("a"), node("b")], ["a.out>b.in"], { name: "ship", loops: [{ id: "review", kind: "bounded", members: ["a", "b"], max_iter: 3 }] as never });
const defs = [{ id: "a", name: "Writer", node_type: "agent" }, { id: "b", name: "Reader", node_type: "agent" }] as never;
const run = (id: string, over: object = {}) => ({ run: runOf({ a: step("completed"), b: step("running") }, { run_id: id, name: `Run ${id}`, pipeline_name: "ship", pipeline_id: "ship", node_defs: defs, ...over }), pipeline: ship });
const page = (name: string, over: object = {}) => ({ name, title: name, root: `/pages/${name}/`, directory: "/srv", run_id: null, node_id: null, guide: null, owner: null, project_id: null, created_at: "2026-12-23T09:00:00Z", ...over });
const talks = { iter: 1, status: "running", interactive: true, started_at: "2026-12-23T09:50:00Z", completed_at: null };
const failed = { nodes: { a: { ...step("failed"), node_id: "a" }, b: { ...step("running", { iterations: [talks] as never }), node_id: "b" } } };
const WORLD: World = { pipelines: { ship }, runs: { r1: run("r1"), r2: run("r2") }, triggers: [trigger("nightly", "ship"), trigger("weekly", "ship")] };
const store = () => useEditStore.getState();
/** What the centre shows: its tabs, then what is drawn under them. */
const visible = (el: Element | null) => el !== null && el.closest("[hidden]") === null;
const centre = () => [
  look("tab-list")?.join(" ") ?? "no tab",
  [["center-empty", "empty"], ["chat-page", "chat"]].filter(([id]) => visible(document.querySelector(`[data-testid=${id}]`))).map(([, what]) => what)
    .concat(visible(document.querySelector(".react-flow")) ? ["canvas"] : [], [...document.querySelectorAll<HTMLElement>("[data-testid=mounted-page-view]")].filter(visible).map((el) => `page ${el.dataset.page ?? ""}`)).join(" + ") || "nothing",
].join(" | ");

it("shows in the centre the tab chosen, a page or a pipeline, and what to do when there is none", async () => {
  const Mark = ({ context }: DecorationProps) => <span data-testid="mark">{context.run?.id ?? "none"}</span>;
  await openShell("", { ...WORLD, before: (d) => {
    d.on("GET /pages", [page("design"), page("notes", { guide: [{ title: "Start", text: "Read this first", link: "#top" }] })]);
    d.on("GET /ext", [anExtension("demo", [place("topbar/account", "decoration", "Mark")])]);
    setBundleLoader(async () => ({ Mark }));
  } });
  const seen: unknown[] = [["nothing open", centre(), look("center-empty")]];
  const folded: unknown[] = [];
  /** The Run the extensions act on: the one on screen, or the one under a page. */
  const acts = [at("mark").textContent];
  const go = async (what: string, gesture: Promise<unknown>) => {
    await gesture;
    await settle(300);
    seen.push([what, centre(), window.location.hash, shown("guide-panel")]);
    folded.push(document.getElementById("right")!.dataset.collapsed === "true");
    acts.push(at("mark").textContent);
  };
  await go("a page", typed("#/pages/design"));
  await go("another, with a guide", typed("#/pages/notes"));
  await go("Home", click("topbar-home"));
  await go("a run", follow("#/runs/r1"));
  await go("the page again", typed("#/pages/notes"));
  await go("a run of the list", click(document.querySelector('main [title="Run r2"]')!));
  await go("its other tab, in the strip", click(screen.getAllByRole("tab", { name: /Run r1/ })[0]));
  // Its row is lit, and its panel follows.
  seen.push([store().selection, look(document.querySelector("main [aria-current=true]")!)![0].match(/Run r./)![0], look(document.querySelector("#right")!)!.find((line) => line.startsWith("the terminal of"))]);
  await go("the page once more", typed("#/pages/notes"));
  // A pipeline taken in its list comes over the page.
  await click("left-tab-library");
  await settle(300);
  await go("a pipeline of the list", click(screen.getByRole("button", { name: /^Select ship/ })));
  await go("the page once more", typed("#/pages/notes"));
  await click("left-tab-triggers");
  await go("a trigger", click(document.querySelector('main [title="nightly"]')!));
  await go("a page over it", typed("#/pages/design"));
  await go("Home", click("topbar-home"));
  // Nothing on the right: neither for a page without a guide, nor for the home.
  expect(folded).toEqual([true, false, true, false, false, false, false, false, true, false, false, true, true]);
  // Not settled: what a page opened over a pipeline keeps of the Run left before it.
  expect(acts).toEqual(["none", "none", "none", "none", "r1", "r1", "r2", "r1", "r1", "none", expect.any(String), "none", "none", "none"]);
  await click("center-new-run");
  await settle(300);
  seen.push(screen.getAllByRole("dialog").at(-1)!.getAttribute("aria-label"));
  expect(seen).toEqual([
    ["nothing open", "no tab | empty", ["<workflow> No document open [<play>New run]"]],
    ["a page", "[on <book-open> design <x>‹Close›]‹/pages/design/› | page design", "#/pages/design", false],
    [
      "another, with a guide",
      "[<book-open> design <x>‹Close›]‹/pages/design/› [on <book-open> notes <x>‹Close›]‹/pages/notes/› | page notes",
      "#/pages/notes",
      true,
    ],
    ["Home", "[<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | empty", "", false],
    [
      "a run",
      "[on <loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | canvas",
      "#/runs/r1",
      false,
    ],
    [
      "the page again",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<book-open> design <x>‹Close›]‹/pages/design/› [on <book-open> notes <x>‹Close›]‹/pages/notes/› | page notes",
      "#/pages/notes",
      true,
    ],
    [
      "a run of the list",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [on <loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | canvas",
      "#/runs/r2",
      false,
    ],
    [
      "its other tab, in the strip",
      "[on <loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | canvas",
      "#/runs/r1",
      false,
    ],
    [
      { kind: "node", id: "b" },
      "Run r1",
      "the terminal of pdo-r1-b-iter-1",
    ],
    [
      "the page once more",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<book-open> design <x>‹Close›]‹/pages/design/› [on <book-open> notes <x>‹Close›]‹/pages/notes/› | page notes",
      "#/pages/notes",
      true,
    ],
    [
      "a pipeline of the list",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [on <file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | canvas",
      "#/pipelines/instance/ship",
      false,
    ],
    [
      "the page once more",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› [on <book-open> notes <x>‹Close›]‹/pages/notes/› | page notes",
      "#/pages/notes",
      true,
    ],
    [
      "a trigger",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [on <file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | canvas",
      "#/pipelines/instance/ship",
      false,
    ],
    [
      "a page over it",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [on <book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | page design",
      "#/pages/design",
      false,
    ],
    [
      "Home",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› [<book-open> notes <x>‹Close›]‹/pages/notes/› | empty",
      "",
      false,
    ],
    "New Run",
  ]);
});

it("only shows a Run that was put away, its pipeline still to edit", async () => {
  const away = run("r1", { status: "archived" });
  await openShell("#/runs/r1/nodes/a", { ...WORLD, runs: { ...WORLD.runs, r1: away }, before: (d) => d.on("GET /runs", ({ query }: { query: Record<string, string> }) => [listed((query.archived ? away : WORLD.runs!.r2).run)]) });
  const seen: unknown[] = [];
  const say = async (what: string) => {
    seen.push([what, look("edit-toolbar"), await press("z", { ctrlKey: true }, document.body), await press("s", { ctrlKey: true }, document.body), shown("save-version-modal")]);
    if (shown("save-version-cancel")) await click("save-version-cancel");
  };
  await say("the run");
  // The section of the list that holds it is open.
  seen.push(look("run-archived-section")!.some((line) => line.includes("Run r1")));
  await follow("#/pipelines/instance/ship");
  await settle(1000);
  store().updateNode("a", { name: "Drafter" });
  await settle(500);
  await say("its pipeline");
  expect(seen).toEqual([
    [
      "the run",
      ["[<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<search> Search the Run's transcripts] [<info> Pipeline info]"],
      true,
      true,
      false,
    ],
    true,
    [
      "its pipeline",
      [
        "[<plus> Add] [<undo2> Undo rename A to Drafter] [off <redo2> Redo] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<bot> Pipeline assistant] [<info> Pipeline info]",
      ],
      false,
      false,
      true,
    ],
  ]);
});

it("reads a Run as a conversation or as a canvas, whichever was chosen", async () => {
  await openShell("#/runs/r1", { ...WORLD, runs: { ...WORLD.runs, r3: run("r3", failed) }, before: (d) => d.on("GET /pages", [page("design")]) });
  const seen: unknown[] = [centre()];
  const go = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(500), seen.push([what, centre(), window.location.hash, look("chat-breadcrumb")?.join(" ") ?? null]));
  await go("the chat view", click("run-chat-mode"));
  await go("another run", follow("#/runs/r2"));
  await go("a page", typed("#/pages/design"));
  await go("back to a run", follow("#/runs/r1"));
  await go("a pipeline", follow("#/pipelines/instance/ship"));
  await go("a run again", follow("#/runs/r1"));
  // Its keys are Settings' while Settings is open.
  const rail = () => shown("runs-rail");
  await click("open-settings");
  await settle(300);
  await press("[", {}, document.body);
  seen.push(rail());
  await click("open-settings");
  await settle(300);
  await go("the canvas", click("chat-open-canvas"));
  await go("the other run", follow("#/runs/r2"));
  // The canvas opens on the node that failed, the chat view on the one that talks: picking the first is a choice, and has its address.
  await click("run-chat-mode");
  await go("a run with a failure", follow("#/runs/r3"));
  await go("the node that failed", click(document.querySelector("[data-testid=chat-path-pick][data-node=a]")!));
  await go("Back", back());
  expect(seen).toEqual([
    "[on <loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› | canvas",
    ["the chat view", "no tab | chat", "#/runs/r1", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
    ["another run", "no tab | chat", "#/runs/r2", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
    [
      "a page",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [on <book-open> design <x>‹Close›]‹/pages/design/› | page design",
      "#/pages/design",
      null,
    ],
    ["back to a run", "no tab | chat", "#/runs/r1", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
    [
      "a pipeline",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [on <file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› | canvas",
      "#/pipelines/instance/ship",
      null,
    ],
    ["a run again", "no tab | chat", "#/runs/r1", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
    false,
    [
      "the canvas",
      "[on <loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [<loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› | canvas",
      "#/runs/r1",
      null,
    ],
    [
      "the other run",
      "[<loader-circle: Running> Run r1 <x>‹Close›]‹Run r1› [on <loader-circle: Running> Run r2 <x>‹Close›]‹Run r2› [<file-code-corner> ship.yaml <x>‹Close›]‹ship.yaml› [<book-open> design <x>‹Close›]‹/pages/design/› | canvas",
      "#/runs/r2",
      null,
    ],
    ["a run with a failure", "no tab | chat", "#/runs/r3", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
    ["the node that failed", "no tab | chat", "#/runs/r3/nodes/a", "ship‹Pipeline: ship› <chevron-right> Writer‹Node: Writer› 1/3‹Lap 1 of 3 of the loop›"],
    ["Back", "no tab | chat", "#/runs/r3/nodes/b", "ship‹Pipeline: ship› <chevron-right> Reader‹Node: Reader› 1/3‹Lap 1 of 3 of the loop›"],
  ]);
});

it("follows the last link only, an earlier one answered late", async () => {
  await openShell("", WORLD);
  const late = held(null);
  daemon.on("GET /runs/r1", () => late.answer().then(() => WORLD.runs!.r1.run));
  await follow("#/runs/r1");
  await follow("#/runs/r2");
  const seen = [[store().activeTabId, window.location.hash]];
  late.release();
  await settle(1000);
  seen.push([store().activeTabId, window.location.hash]);
  // The same link twice, gone elsewhere since: its first answer does not come back to it.
  const first = held(null);
  let asked = 0;
  daemon.on("GET /runs/r1", () => (asked++ === 0 ? first.answer().then(() => WORLD.runs!.r1.run) : WORLD.runs!.r1.run));
  await follow("#/runs/r1/nodes/a");
  await follow("#/runs/r2");
  await follow("#/runs/r1/nodes/a");
  await act(async () => store().setSelection({ kind: "node", id: "b" } as never));
  await settle(300);
  first.release();
  await settle(1000);
  seen.push([store().selection.id, window.location.hash]);
  expect(seen).toEqual([["__run__r2", "#/runs/r2"], ["__run__r2", "#/runs/r2"], ["b", "#/runs/r1/nodes/a"]]);
});

it("does nothing of a link left for another before its answer, nor says anything of it", async () => {
  const seen: unknown[] = [];
  for (const [link, read, answer] of [
    ["#/runs/gone", "GET /runs/gone", null],
    ["#/pages/design", "GET /pages", [page("design")]],
    ["#/pages/gone", "GET /pages", []],
    ["#/pipelines/instance/ship", "GET /pipelines/ship", null],
    ["#/pipelines/gone", "GET /pipelines", []],
  ] as const) {
    await openShell("", WORLD);
    const late = held(answer);
    daemon.on(read, () => late.answer().then((what) => (what === null ? Promise.reject(new Error("away")) : what)));
    await (link.startsWith("#/pages") ? typed(link) : follow(link));
    await follow("#/runs/r2");
    late.release();
    await settle(1000);
    seen.push([link, store().activeTabId, window.location.hash, look(document.querySelector(".d-toasts") ?? document.createElement("p"))!.join(" "), shown("mounted-page-view")]);
    await closeShell();
  }
  expect(seen).toEqual([
    ["#/runs/gone", "__run__r2", "#/runs/r2", "", false],
    ["#/pages/design", "__run__r2", "#/runs/r2", "", false],
    ["#/pages/gone", "__run__r2", "#/runs/r2", "", false],
    ["#/pipelines/instance/ship", "__run__r2", "#/runs/r2", "", false],
    ["#/pipelines/gone", "__run__r2", "#/runs/r2", "", false],
  ]);
});

it("reads what it needs once to open, and again when the daemon is back", async () => {
  const count = (lines: string[]) => {
    const paths = lines.map((l) => l.replace(/^(POST.*?) \{.*/, "$1").replace(/^GET /, ""));
    return [...new Set(paths)].sort().map((l) => (paths.filter((x) => x === l).length > 1 ? `${l} ×${paths.filter((x) => x === l).length}` : l)).join(" ");
  };
  const { reads } = await openShell("", WORLD);
  daemon.down(true);
  await settle(200);
  daemon.sent(/./);
  daemon.down(false);
  await settle(5000);
  expect([count(reads), count(daemon.sent(/./))]).toEqual([
    `/actors/me /actors/me/appearance ×2 /disk/health /ext /library /marketplace /pipelines ×2 /projects ×2 /projects/deleted ×2 /repos/recent /runs ×3 /runs {"archived":"only","offset":"0","limit":"0"} ×2 /runs/costs {"ids":"r1,r2"} /runs/presences /sessions ×3 /sessions/support ×2 /triggers ×2 /triggers/health ×2 /update ×2 POST /authorize ×4`,
    `/actors/me /actors/me/appearance /pipelines /projects /projects/deleted /runs ×2 /runs {"archived":"only","offset":"0","limit":"0"} /runs/presences /sessions ×2 /sessions/support /triggers /triggers/health /update POST /authorize ×2`,
  ]);
});

it("keeps in sight what is ticked in a list left for another, and asks nothing new of who only has archived Runs", async () => {
  await openShell("", { ...WORLD, runs: {}, before: (d) => d.on("GET /runs", ({ query }: { query: Record<string, string> }) => (query.archived ? [{ run_id: "r0" }] : [])) });
  /** Its three tabs, and the mark of one left with something ticked. */
  const tabs = () => [look(document.querySelector("[role=tablist]")!), ...[...document.querySelectorAll("[data-testid^=tab-badge-]")].map((dot) => dot.closest("[role=tab]")!.getAttribute("aria-label") + ": " + dot.getAttribute("aria-label"))];
  const seen: unknown[] = [shown("tour-welcome"), tabs()];
  await click("left-tab-triggers");
  await settle(300);
  for (const name of ["nightly", "weekly"]) await click(screen.getByLabelText(`Select ${name}`));
  await click("left-tab-library");
  await settle(300);
  seen.push(tabs());
  expect(seen).toEqual([
    false,
    [["[on <play> Runs] [<calendar-clock> Triggers] [<workflow> Pipelines]"]],
    [["[<play> Runs] [<calendar-clock> Triggers] [on <workflow> Pipelines]"], "Triggers: 2 selected"],
  ]);
});

it("names its own icons, and opens the command field by its key alone or a press", async () => {
  await openShell("", { ...WORLD });
  await press("Escape");
  const seen: unknown[] = [];
  for (const id of ["topbar-mark-home", "topbar-home", "topbar-new-run", "open-marketplace", "open-stats", "dark-mode-toggle", "open-settings"]) seen.push((await hint(at(id))).join(" "));
  await click("dark-mode-toggle");
  seen.push((await hint(at("dark-mode-toggle"))).join(" "));
  const open = () => shown("command-palette");
  for (const [what, key, keys] of [["Ctrl+Shift+K", "K", { ctrlKey: true, shiftKey: true }], ["Ctrl+Alt+K", "k", { ctrlKey: true, altKey: true }], ["K", "k", {}], ["Cmd+K", "k", { metaKey: true }], ["Cmd+K again", "k", { metaKey: true }]] as const) seen.push([what, await press(key, keys, document.body), open()]);
  await click("command-field");
  seen.push(open());
  expect(seen).toEqual([
    "Home",
    "Home",
    "New run",
    "Marketplace",
    "Stats",
    "Dark mode off",
    "Settings",
    "Dark mode on",
    ["Ctrl+Shift+K", true, false],
    ["Ctrl+Alt+K", true, false],
    ["K", true, false],
    ["Cmd+K", false, true],
    ["Cmd+K again", false, false],
    true,
  ]);
});
