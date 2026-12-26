import { useEffect } from "react";
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, onTestFinished, vi } from "vitest";
import { RAIL_PX } from "../lib/paneSizes";
import { useEditStore } from "../pipeline/store/editStore";
import type { PageProps } from "../shared/extensions/contract";
import { openSettings } from "../shared/extensions/settingsOpener";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step } from "../test/runs";
import { settingsDaemon } from "../test/settingsDaemon";
import { back, closeShell, daemon, follow, openShell, typed, type World } from "../test/shell";
import { at, click, look, press, settle, shown, type } from "../test/steps";
import { held } from "../test/workspaceDaemon";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** The windows that cover the app (Settings, Stats, the Marketplace, the pages of the extensions), and its panels. */
afterEach(closeShell);

const ship = flow([node("a"), node("b")], ["a.out>b.in"], { name: "ship" });
const WORLD: World = {
  pipelines: { ship },
  runs: { r1: { run: runOf({ a: step("running") }, { pipeline_name: "ship", pipeline_id: "ship", node_defs: [{ id: "a", name: "A", node_type: "agent" }, { id: "b", name: "B", node_type: "agent" }] as never }), pipeline: ship } },
};
let settings: object;
/** The app over a daemon that has settings, and the extension `demo` with `contributions`. */
async function open(address = "", contributions: object[] = []) {
  settings = settingsDaemon().settings();
  await openShell(address, {
    ...WORLD,
    before: (d) => {
      d.on("GET /settings", () => settings);
      d.on("PUT /settings", ({ body }: { body: { session_cap: number } }) => (settings = { ...settings, session_cap: { ...(settings as { session_cap: object }).session_cap, stored: body.session_cap, effective: body.session_cap, source: "stored" } }));
      if (contributions.length) d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions } }]);
    },
  });
}
/** What covers the app, the icons pressed in the bar, the tab under it, the address. */
const here = () => [
  ["settings-surface", "stats-modal", "marketplace-surface", "demo-page", "settings-confirm-close", "changelog-modal"].filter(shown).join(" + ") || "the app",
  [...document.querySelectorAll('[data-testid=topbar] [aria-pressed=true]')].map((el) => el.getAttribute("aria-label") ?? el.textContent).filter((l) => l !== "Dark mode").join(" ") || "-",
  useEditStore.getState().activeTabId ?? "home",
  window.location.hash || "/",
].join(" | ");
const seen: unknown[] = [];
const go = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, here()]));

const page = (id: string, location: string) => ({ location, id, label: `${id} of Demo`, type: "page", component: "Page" });
let guard: () => boolean | Promise<boolean>;
const Page = ({ context, shell }: PageProps) => {
  useEffect(() => shell.setCloseGuard(() => guard()), [shell]);
  return <p data-testid="demo-page">{`${context.location} at ${context.path}`}</p>;
};

it("opens one window at a time, its icon pressed, a second click closing it", async () => {
  seen.length = 0;
  await open("#/runs/r1");
  for (const id of ["open-stats", "open-stats", "open-settings", "open-settings", "open-marketplace", "open-stats", "open-settings", "open-marketplace", "open-settings", "open-stats", "open-marketplace", "open-marketplace"]) await go(id, click(id));
  await click("open-settings");
  await settle(300);
  await click("settings-category-diagnostics");
  await go("the prices, from Settings", click("settings-open-stats-pricing"));
  seen.push(at("stats-pricing-trigger").getAttribute("aria-expanded"), [...at("stats-modal").querySelectorAll("[role=tab][aria-selected=true]")].map((el) => el.textContent));
  await click("open-stats");
  await click("open-stats");
  await settle(300);
  seen.push([...at("stats-modal").querySelectorAll("[role=tab][aria-selected=true]")].map((el) => el.textContent));
  await click("open-stats");
  await click("open-settings");
  await go("Escape", press("Escape"));
  await click("open-stats");
  await go("a link to a run", follow("#/runs/r1/nodes/b"));
  await click("open-marketplace");
  await go("a link to a run, from the Marketplace", follow("#/runs/r1/nodes/a"));
  await click("open-stats");
  await go("Home", click("topbar-home"));
  expect(seen).toEqual([
    ["open-stats", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    ["open-stats", "the app | - | __run__r1 | #/runs/r1"],
    ["open-settings", "settings-surface | Settings | __run__r1 | #/runs/r1"],
    ["open-settings", "the app | - | __run__r1 | #/runs/r1"],
    ["open-marketplace", "marketplace-surface | Marketplace | __run__r1 | #/runs/r1"],
    ["open-stats", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    ["open-settings", "settings-surface | Settings | __run__r1 | #/runs/r1"],
    ["open-marketplace", "marketplace-surface | Marketplace | __run__r1 | #/runs/r1"],
    ["open-settings", "settings-surface | Settings | __run__r1 | #/runs/r1"],
    ["open-stats", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    ["open-marketplace", "marketplace-surface | Marketplace | __run__r1 | #/runs/r1"],
    ["open-marketplace", "the app | - | __run__r1 | #/runs/r1"],
    ["the prices, from Settings", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    "true",
    ["Cost"],
    ["Runs"],
    ["Escape", "the app | - | __run__r1 | #/runs/r1"],
    ["a link to a run", "the app | - | __run__r1 | #/runs/r1/nodes/b"],
    ["a link to a run, from the Marketplace", "the app | - | __run__r1 | #/runs/r1/nodes/a"],
    ["Home", "the app | - | home | /"],
  ]);
});

it("leaves Settings with a change in it only once asked, and then does what was wanted", async () => {
  seen.length = 0;
  await open("#/runs/r1");
  const dirty = async () => {
    await click("open-settings");
    await settle(300);
    if (!(at("setting-session-cap") as HTMLInputElement).value.startsWith("7")) await type("setting-session-cap", "7");
  };
  const button = (name: RegExp) => click(within(at("settings-confirm-close")).getByRole("button", { name }));
  await dirty();
  await go("Stats wanted", click("open-stats"));
  await go("kept", button(/Keep editing/));
  await go("wanted again", click("open-stats"));
  await go("discarded", button(/Discard/));
  await dirty();
  await go("a run followed", follow("#/runs/r1/nodes/b"));
  await go("discarded", button(/Discard/));
  await dirty();
  await go("Escape", press("Escape"));
  await go("kept", button(/Keep editing/));
  await go("its own icon", click("open-settings"));
  await go("kept", button(/Keep editing/));
  await click("open-settings");
  await go("saved", button(/Save/));
  const sent = daemon.sent();
  // The page of an extension, wanted then given up: it goes, Settings stays.
  await closeShell();
  setBundleLoader(async () => ({ Page }));
  guard = () => true;
  await open("#/runs/r1", [page("board", "topbar/start")]);
  await dirty();
  await go("a page wanted", click(screen.getByRole("button", { name: "board of Demo" })));
  await go("kept", button(/Keep editing/));
  expect([seen, sent]).toEqual([
    [
      ["Stats wanted", "settings-surface + settings-confirm-close | Settings | __run__r1 | #/runs/r1"],
      ["kept", "settings-surface | Settings | __run__r1 | #/runs/r1"],
      ["wanted again", "settings-surface + settings-confirm-close | Settings | __run__r1 | #/runs/r1"],
      ["discarded", "stats-modal | Stats | __run__r1 | #/runs/r1"],
      ["a run followed", "settings-surface + settings-confirm-close | Settings | __run__r1 | #/runs/r1/nodes/b"],
      ["discarded", "the app | - | __run__r1 | #/runs/r1/nodes/b"],
      ["Escape", "settings-surface + settings-confirm-close | Settings | __run__r1 | #/runs/r1/nodes/b"],
      ["kept", "settings-surface | Settings | __run__r1 | #/runs/r1/nodes/b"],
      ["its own icon", "settings-surface + settings-confirm-close | Settings | __run__r1 | #/runs/r1/nodes/b"],
      ["kept", "settings-surface | Settings | __run__r1 | #/runs/r1/nodes/b"],
      ["saved", "the app | - | __run__r1 | #/runs/r1/nodes/b"],
      ["a page wanted", "settings-surface + demo-page + settings-confirm-close | board of Demo Settings | __run__r1 | #/ext/demo/topbar/start"],
      ["kept", "settings-surface | Settings | __run__r1 | #/runs/r1"],
    ],
    [`PUT /settings {"session_cap":7}`],
  ]);
});


it("shows the page of an extension in place of the other windows, and asks it before it goes", async () => {
  seen.length = 0;
  guard = () => true;
  setBundleLoader(async () => ({ Page }));
  await open("#/runs/r1", [page("board", "topbar/start"), page("mail", "topbar/end"), page("prefs", "settings/page")]);
  await click("open-stats");
  const entry = (name: string) => click(screen.getByRole("button", { name }));
  await go("the page of the bar", entry("board of Demo"));
  await go("the other one", entry("mail of Demo"));
  guard = () => false;
  await go("open-stats, refused by it", click("open-stats"));
  guard = () => true;
  await go("open-stats, let go", click("open-stats"));
  await go("the other one", entry("mail of Demo"));
  await go("again", entry("mail of Demo"));
  await go("by its link", follow("#/ext/demo/topbar/start/a/b"));
  seen.push(look("demo-page"));
  guard = () => false;
  for (const id of ["open-stats", "open-settings", "open-marketplace"]) await go(`${id}, refused`, click(id));
  let answer!: (yes: boolean) => void;
  guard = () => new Promise((resolve) => (answer = resolve));
  await go("open-stats, asked", click("open-stats"));
  answer(true);
  await settle(300);
  seen.push(["yes", here()]);
  guard = () => true;
  await go("the page of its settings, by its link", follow("#/ext/demo/settings/page"));
  await click("open-marketplace");
  await settle(300);
  await go("and over the Marketplace", follow("#/ext/demo/settings/page"));
  await click("open-settings");
  await settle(300);
  const late = held(null);
  daemon.on("GET /pipelines/ship", () => late.answer());
  await go("a page left by the link of a pipeline, on its way", follow("#/ext/demo/topbar/start").then(() => typed("#/pipelines/instance/ship")));
  expect(seen).toEqual([
    ["the page of the bar", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start"],
    ["the other one", "demo-page | mail of Demo | __run__r1 | #/ext/demo/topbar/end"],
    ["open-stats, refused by it", "demo-page | mail of Demo | __run__r1 | #/ext/demo/topbar/end"],
    ["open-stats, let go", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    ["the other one", "demo-page | mail of Demo | __run__r1 | #/ext/demo/topbar/end"],
    ["again", "the app | - | __run__r1 | #/runs/r1"],
    ["by its link", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start/a/b"],
    ["topbar/start at a/b"],
    ["open-stats, refused", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start/a/b"],
    ["open-settings, refused", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start/a/b"],
    ["open-marketplace, refused", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start/a/b"],
    ["open-stats, asked", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start/a/b"],
    ["yes", "stats-modal | Stats | __run__r1 | #/runs/r1"],
    ["the page of its settings, by its link", "settings-surface + demo-page | Settings | __run__r1 | #/ext/demo/settings/page"],
    ["and over the Marketplace", "settings-surface + demo-page | Settings | __run__r1 | #/ext/demo/settings/page"],
    ["a page left by the link of a pipeline, on its way", "the app | - | __run__r1 | #/pipelines/instance/ship"],
  ]);
});

it("opens Settings where an extension asks, and moves it there when it is open", async () => {
  await open("#/runs/r1");
  const shownPage = () => document.querySelector("[data-testid=settings-surface] [role=tab][aria-selected=true]")?.textContent ?? null;
  const seen: unknown[] = [];
  const ask = async (position: object) => {
    let done!: boolean;
    act(() => void (done = openSettings(position as never)));
    await settle(300);
    seen.push([done, shownPage(), (document.querySelector("[data-testid=setting-session-cap]") as HTMLInputElement)?.value]);
  };
  await ask({ category: "agents" });
  await type("setting-session-cap", "7");
  // What was being typed stays.
  await ask({ category: "system" });
  await closeShell();
  seen.push(openSettings({ category: "agents" }));
  // The page of an extension is asked first there too, and nothing else moves while it thinks.
  setBundleLoader(async () => ({ Page }));
  await open("#/ext/demo/settings/page", [page("prefs", "settings/page"), page("board", "topbar/start")]);
  guard = () => false;
  await ask({ category: "agents" });
  let answer!: (yes: boolean) => void;
  guard = () => new Promise((resolve) => (answer = resolve));
  await click(screen.getByRole("button", { name: "Close settings" }));
  await click("open-stats");
  await click("open-settings");
  await follow("#/ext/demo/topbar/start");
  seen.push([shownPage(), here()]);
  answer(true);
  await settle(300);
  seen.push(here());
  guard = () => true;
  expect(seen).toEqual([
    [true, "Agents", "20"],
    [true, "System", "7"],
    false,
    [true, "Pprefs of Demo", "20"],
    ["Pprefs of Demo", "settings-surface + demo-page | Settings | home | /"],
    "the app | - | home | /",
  ]);
});

it("does not hold the browser's Back, and starts Stats afresh each time", async () => {
  const seen: unknown[] = [];
  // Its address waits for the extension.
  const late = held([]);
  await openShell("#/ext/demo/topbar/start", { ...WORLD, before: (d) => d.on("GET /ext", () => late.answer()) });
  seen.push(here());
  await closeShell();
  guard = () => false;
  setBundleLoader(async () => ({ Page }));
  await open("#/runs/r1", [page("board", "topbar/start")]);
  await follow("#/ext/demo/topbar/start");
  seen.push(here());
  await back();
  seen.push(here());
  const period = () => [...at("stats-modal").querySelectorAll("[data-testid^=stats-period-][aria-pressed=true]")].map((el) => el.textContent);
  await click("open-stats");
  seen.push(period());
  await click("stats-period-7d");
  seen.push(period());
  await click("open-stats");
  await click("open-stats");
  seen.push(period());
  await click("open-stats");
  // A page closed gives its place in the address back; Home is a step of its own.
  guard = () => true;
  await follow("#/ext/demo/topbar/start");
  const length = window.history.length;
  await click(screen.getByRole("button", { name: "board of Demo" }));
  await settle(300);
  seen.push([here(), window.history.length - length]);
  await click("topbar-home");
  await settle(300);
  await follow("#/ext/demo/topbar/start");
  await click("topbar-home");
  await settle(300);
  seen.push(here());
  await back();
  seen.push(here());
  expect(seen).toEqual(["the app | - | home | #/ext/demo/topbar/start", "demo-page | board of Demo | __run__r1 | #/ext/demo/topbar/start", "the app | - | __run__r1 | #/runs/r1", ["30d"], ["7d"], ["30d"], ["the app | - | __run__r1 | #/runs/r1", 1], "the app | - | home | /", "demo-page | board of Demo | home | #/ext/demo/topbar/start"]);
});

it("folds nothing on a phone, and remembers it for a wide screen", async () => {
  localStorage.setItem("pdo.ui.collapsed.runs", "1");
  await open();
  const wide = async (width: number) => {
    vi.stubGlobal("innerWidth", width);
    act(() => void window.dispatchEvent(new Event("resize")));
    await settle();
    return shown("runs-rail");
  };
  const seen: unknown[] = [shown("runs-rail"), await wide(390)];
  await press("[", {}, document.body);
  seen.push(shown("runs-rail"), await wide(1440));
  expect(seen).toEqual([true, false, false, true]);
});

it("folds the list and the panel of a node into rails, and brings them back", async () => {
  seen.length = 0;
  // Wide enough for the canvas to keep its third with both panels open.
  const was = window.innerWidth;
  onTestFinished(() => void (window.innerWidth = was));
  window.innerWidth = 1600;
  await open("#/runs/r1/nodes/a");
  const panels = () => [look("runs-rail"), look("detail-rail"), ["left", "right"].map((id) => document.getElementById(id)!.dataset.collapsed ?? "false").join(" ")];
  /** The width of a panel: its share of the window, less the rails beside the panels. What a folded one leaves goes to the centre. */
  const width = (id: string) => {
    const share = (panel: string) => Number(document.getElementById(panel)!.style.flexGrow);
    return Math.round((share(id) / (share("left") + share("center") + share("right"))) * (window.innerWidth - RAIL_PX * document.querySelectorAll(".sh-rail").length));
  };
  /** The bar that widens a panel: none beside a folded one. */
  const divider = (id: string) => {
    const bar = document.getElementById(`${id}-pane-handle`)!;
    return `${bar.classList.contains("invisible") ? "no bar" : "a bar"}${bar.getAttribute("aria-disabled") === "true" || bar.hasAttribute("data-disabled") ? ", held" : ""}`;
  };
  const widths: unknown[] = [width("left"), width("right")];
  const step_ = async (what: string, gesture: Promise<unknown>, pane?: string) => (await gesture, await settle(300), seen.push([what, ...panels()]), pane && widths.push([what, width(pane), divider(pane)]));
  await step_("both open", Promise.resolve());
  await step_("the list", click(document.querySelector('[aria-label="Collapse the Runs list"]')!), "left");
  await step_("the panel", click(document.querySelector('[aria-label="Collapse the node panel"]')!), "right");
  await step_("[", press("[", {}, document.body), "left");
  await step_("]", press("]", {}, document.body), "right");
  await step_("both again", press("[", {}, document.body).then(() => press("]", {}, document.body)));
  await step_("the rail of the list", click(within(at("runs-rail")).getByRole("button", { name: /Expand/ })));
  await step_("the rail of the node", click(within(at("detail-rail")).getByRole("button", { name: /Expand/ })));
  await click("open-stats");
  await settle(300);
  await step_("[ under Stats", press("[", {}, document.body));
  await click("open-stats");
  await settle(300);
  await click("topbar-home");
  await step_("] with nothing to show", press("]", {}, document.body));
  // Nothing was folded for the next one.
  await step_("a node after it", follow("#/runs/r1/nodes/a"));
  // The widths this browser kept, given back to a list folded then opened again.
  await closeShell();
  for (const [key, value] of Object.entries({ "pdo.layout.run": `{"left":20,"center":50,"right":30}`, "pdo.layout.run.width": `${window.innerWidth}` })) localStorage.setItem(key, value);
  await open("#/runs/r1/nodes/a");
  widths.push(["kept", width("left"), width("right")]);
  for (let i = 0; i < 2; i++) await press("[", {}, document.body).then(() => settle(300));
  widths.push(["the list back", width("left")]);
  // In a narrower window they keep their pixels, not their share.
  await closeShell();
  for (const [key, value] of Object.entries({ "pdo.layout.run": `{"left":20,"center":55,"right":25}`, "pdo.layout.run.width": `${window.innerWidth * 1.25}` })) localStorage.setItem(key, value);
  await open("#/runs/r1/nodes/a");
  widths.push(["in a narrower window", width("left"), width("right")]);
  expect(widths).toEqual([
    260,
    400,
    ["the list", 0, "no bar, held"],
    ["the panel", 0, "no bar, held"],
    ["[", 260, "a bar"],
    ["]", 400, "a bar"],
    ["kept", 320, 480],
    ["the list back", 320],
    ["in a narrower window", 400, 500],
  ]);
  expect(seen).toEqual([
    ["both open", null, null, "false false"],
    ["the list", ["[<panel-left-open> Expand the Runs list] [Runs]‹Expand the Runs list›", "<loader-circle: 1 Run running>"], null, "true false"],
    [
      "the panel",
      ["[<panel-left-open> Expand the Runs list] [Runs]‹Expand the Runs list›", "<loader-circle: 1 Run running>"],
      ["[<panel-right-open> Expand the node panel] [A]‹Expand the node panel›"],
      "true true",
    ],
    ["[", null, ["[<panel-right-open> Expand the node panel] [A]‹Expand the node panel›"], "false true"],
    ["]", null, null, "false false"],
    [
      "both again",
      ["[<panel-left-open> Expand the Runs list] [Runs]‹Expand the Runs list›", "<loader-circle: 1 Run running>"],
      ["[<panel-right-open> Expand the node panel] [A]‹Expand the node panel›"],
      "true true",
    ],
    ["the rail of the list", null, ["[<panel-right-open> Expand the node panel] [A]‹Expand the node panel›"], "false true"],
    ["the rail of the node", null, null, "false false"],
    ["[ under Stats", null, null, "false false"],
    ["] with nothing to show", null, null, "false true"],
    ["a node after it", null, null, "false false"],
  ]);
});

it("asks the browser to hold a page closed with unsaved work", async () => {
  await open("#/pipelines/instance/ship");
  const leaves = () => {
    const event = new Event("beforeunload", { cancelable: true });
    fireEvent(window, event);
    return !event.defaultPrevented;
  };
  const clean = leaves();
  daemon.down(true);
  useEditStore.getState().updateNode("a", { name: "Drafter" });
  await settle();
  const edited = leaves();
  useEditStore.getState().closeTab("ship");
  await settle();
  expect([clean, edited, leaves()]).toEqual([true, false, true]);
});
