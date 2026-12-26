/** The extensions' actions in the bars and the menus: who may press them, what their command is handed and can do (ADR-0081). */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, refused, settle, Status } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import { SETTINGS_CATEGORIES } from "../../settings/model/settingsCategories";
import BulkActionBar from "../../pipeline/components/BulkActionBar";
import { trackOperation } from "../http/operations";
import RowMenu, { RowMenuItem } from "../ui/RowMenu";
import { resetToasts } from "../ui/toast";
import Toaster from "../ui/Toaster";
import { commandHost } from "./commands";
import type { CommandContext, CommandHost, OpenSettingsTarget, RunEntity } from "./contract";
import { registerPageHost } from "./deepLink";
import { ExtensionActionButtons, ExtensionMenuGroups } from "./ExtensionActions";
import { cleanPrefill, openNewRun, openNewRunAgain, registerNewRunOpener } from "./newRun";
import { openSettings, registerSettingsOpener } from "./settingsOpener";
import { resetExtensions } from "./store";
import { resetTopbarPanels, useTopbarPanels } from "./topbarPanels";
import { extensionUiModule } from "./uiModule";
import { useExtensionBulkActions } from "./useActions";

let daemon: ReturnType<typeof fakeDaemon>;
let called: CommandContext[];
beforeEach(() => {
  daemon = fakeDaemon();
  called = [];
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  resetExtensions();
  resetToasts();
  resetTopbarPanels();
  window.history.replaceState(null, "", "/");
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const RUN: RunEntity = { kind: "run", id: "r1", name: "Add a cart", pipeline: "ship", status: "running", attributes: {} };
const EXTRA = { entity: RUN };
const SELECTION = { selection: { kind: "run" as const, ids: ["r1", "r2"] } };
const NONE = {};
function Bulk() {
  const actions = useExtensionBulkActions("runs/bulk", SELECTION);
  return actions.length > 0 && <BulkActionBar count={2} actions={actions} onClear={() => {}} labelled />;
}
/** A bar, a row with its menu, and a selection, as the app's screens hold them. */
const Screen = ({ onRow = () => {} }: { onRow?: () => void }) => (
  <>
    <ExtensionActionButtons location="runs/header" extra={NONE} before={<hr />} labelled />
    <div onClick={onRow}>
      <ExtensionActionButtons location="node/toolbar" extra={EXTRA as never} />
      <RowMenu label="More" testId="row" reasons={["Not yours."]}>
        <RowMenuItem>Rename</RowMenuItem>
        <ExtensionMenuGroups location="run/item/menu" extra={EXTRA} />
      </RowMenu>
    </div>
    <Bulk />
    <Toaster />
  </>
);
const say = (id: string) => (context: CommandContext) => void called.push({ ...context, contribution: `${context.contribution} by ${id}` });
const toasts = () => screen.queryAllByTestId(/^toast-(info|error)/).map((t) => `${t.dataset.testid!.slice(6)}: ${t.querySelector(".d-toast__text")!.textContent}`);
const openMenu = async () => {
  fireEvent.click(screen.getByTestId("row"));
  await settle();
  return seen(screen.getByTestId("row-content"));
};
async function hint(name: string) {
  const button = screen.getByRole("button", { name });
  fireEvent.pointerEnter(button);
  fireEvent.pointerMove(button);
  await settle(300);
  const said = screen.queryByRole("tooltip")?.textContent;
  fireEvent.pointerLeave(button);
  return said;
}

it("each place shows its own actions, by extension in a menu, and hands their command what it acts on", async () => {
  const { container } = render(<Screen />);
  // Without an extension, not even the line that parts its actions from the page's.
  expect(container.querySelector("hr")).toBeNull();
  serveExtensions(daemon, [], {});
  await settle();
  expect(seen(container)).toEqual(["[<ellipsis> More]"]);
  cleanup();
  resetExtensions();

  const places = (id: string) => [
    at("run/item/menu", "action", `${id}1`, { command: "go" }), at("pipelines/header", "action", "elsewhere", { command: "go" }), at("runs/header", "action", `${id}2`, { command: "go" }),
    at("runs/header", "page", "go"), at("run/item/menu", "action", `${id}3`, { command: "go" }), at("run/item/menu", "action", "never", { command: "go", when: { eq: ["entity.status", "archived"] } }),
    at("run/item/menu", "action", "lost", { command: "lost" }), at("runs/bulk", "action", `${id}4`, { command: "go" }),
  ];
  serveExtensions(daemon, [anExtension("first", places("a")), anExtension("second", places("b"))], { first: { go: say("first") }, second: { go: say("second") } });
  const onRow = vi.fn();
  const view = render(<Screen onRow={onRow} />);
  await settle();
  expect([seen(view.container), await openMenu(), await hint("a2")]).toEqual([["[A a2] [B b2]", "[<ellipsis> More]", "2 selected [Aa4] [Bb4] [<x> Clear selection]"], ["[Rename]", "---", "First", "[Aa1]", "[Aa3]", "---", "Second", "[Bb1]", "[Bb3]", "<lock> Not yours."], "a2"]);
  for (const name of ["a2", "b4"]) fireEvent.click(screen.getByRole("button", { name, hidden: true }));
  fireEvent.click(screen.getByRole("menuitem", { name: /b3$/ }));
  await settle();
  expect([called, onRow.mock.calls.length]).toEqual([
    [
      { run: null, project: null, location: "runs/header", extension: { id: "first", name: "First" }, contribution: "a2 by first" },
      { run: null, project: null, location: "runs/bulk", selection: { kind: "run", ids: ["r1", "r2"] }, extension: { id: "second", name: "Second" }, contribution: "b4 by second" },
      {
        run: null,
        project: null,
        location: "run/item/menu",
        entity: { kind: "run", id: "r1", name: "Add a cart", pipeline: "ship", status: "running", attributes: {} },
        extension: { id: "second", name: "Second" },
        contribution: "b3 by second",
      },
    ],
    0,
  ]);
});

it("an action its Operation refuses is greyed with the reason, asked once with what it acts on, and hidden until the answer", async () => {
  const guarded = (location: string, id: string, resource: string, verb: unknown) => at(location, "action", `${id} ${location}`, { operation: { resource, verb } });
  const gate = later(null);
  const answer: Record<string, unknown> = { "demo/note": { decision: "deny", reason: "x", sentence: "Only an owner can delete." }, stop: { decision: "deny", reason: "x" } };
  daemon.on("POST /authorize", async ({ body }: { body: unknown }) => {
    await gate.answer();
    return { decisions: (body as { operations: { resource: string; verb: { action?: string } }[] }).operations.map(({ resource, verb }) => answer[verb.action ?? resource] ?? { decision: "allow" }) };
  });
  const actions = [
    guarded("runs/header", "delete", "demo/note", "delete"), at("runs/header", "action", "free"), guarded("node/toolbar", "stop", "run", { action: "stop" }), guarded("node/toolbar", "keep", "run", "update"),
    guarded("run/item/menu", "stop", "run", { action: "stop" }), guarded("run/item/menu", "keep", "run", "update"), guarded("runs/bulk", "delete", "demo/note", "delete"),
  ];
  serveExtensions(daemon, [anExtension("demo", actions)], { demo: Object.fromEntries(actions.map(({ id }) => [id, say("demo")])) });
  const { container } = render(<Screen />);
  await settle();
  const before = seen(container);
  gate.release();
  await settle();
  expect([before, seen(container), daemon.asked(/authorize/)]).toEqual([
    ["[F free]", "[<ellipsis> More]"],
    ["[off D delete runs/header] [F free]", "[off S] [K] [<ellipsis> More]", "2 selected [off Ddelete runs/bulk] [<x> Clear selection]"],
    [
      "POST /authorize {\"operations\":[{\"resource\":\"demo/note\",\"verb\":\"delete\",\"target\":null}]}",
      "POST /authorize {\"operations\":[{\"resource\":\"run\",\"verb\":\"update\",\"target\":\"r1\"},{\"resource\":\"run\",\"verb\":{\"action\":\"stop\"},\"target\":\"r1\"}]}",
      "POST /authorize {\"operations\":[{\"resource\":\"demo/note\",\"verb\":\"delete\",\"target\":null}]}",
    ],
  ]);
  const hints = [await hint("delete runs/header"), await hint("stop node/toolbar"), await hint("keep node/toolbar"), await hint("delete runs/bulk")];
  expect([hints, await openMenu()]).toEqual([
    ["delete runs/headerOnly an owner can delete.", "stop node/toolbarYou don't have the rights to do this.", "keep node/toolbar", "delete runs/bulkOnly an owner can delete."],
    ["[Rename]", "---", "Demo", "[off Sstop run/item/menu]", "[Kkeep run/item/menu]", "<lock> Not yours.", "<lock> You don't have the rights to do this."],
  ]);
  for (const button of screen.getAllByRole("button", { hidden: true })) if (/delete|stop/.test(button.textContent! + button.ariaLabel)) fireEvent.click(button);
  for (const item of screen.getAllByRole("menuitem")) if (/stop/.test(item.textContent!)) fireEvent.click(item);
  await settle();
  expect(called).toEqual([]);
});

it("rights that cannot be read let the action through: the daemon will say no by itself", async () => {
  daemon.on("POST /authorize", new Status(500));
  serveExtensions(daemon, [anExtension("demo", [at("runs/header", "action", "sync", { operation: { resource: "demo/note", verb: "create" } })])], { demo: { sync: say("demo") } });
  render(<Screen />);
  await settle();
  fireEvent.click(screen.getByRole("button", { name: "sync" }));
  await settle();
  expect(called.map((c) => c.contribution)).toEqual(["sync by demo"]);
});

it("asks for more than five hundred rights in several requests, each answer to its own action", async () => {
  daemon.on("POST /authorize", ({ body }: { body: unknown }) => {
    const { operations } = body as { operations: { verb: { action: string } }[] };
    return { decisions: operations.map(({ verb }) => (verb.action === "n600" ? { decision: "deny", reason: "x", sentence: `not ${verb.action}` } : { decision: "allow" })) };
  });
  const many = Array.from({ length: 601 }, (_, i) => at("runs/bulk", "action", `n${i}`, { operation: { resource: "run", verb: { action: `n${i}` } } }));
  serveExtensions(daemon, [anExtension("demo", many)], { demo: Object.fromEntries(many.map(({ id }) => [id, say("demo")])) });
  render(<Bulk />);
  await settle();
  const shown = screen.getAllByTestId(/^bulk-action-demo/);
  const off = shown.filter((b) => b.ariaDisabled === "true").map((b) => b.textContent);
  expect([daemon.asked(/authorize/).map((line) => line.match(/"verb"/g)!.length), shown.length, off]).toEqual([[500, 101], 601, ["Nn600"]]);
});

it("a command that fails says so once, in a toast, and the menu keeps working", async () => {
  daemon.on("POST /demo/refused", refused("You can't sync this."));
  const bundle: Record<string, (context: CommandContext, host: CommandHost) => unknown> = {
    throws: () => { throw new Error("it broke"); },
    rejects: () => Promise.reject("just a word"),
    tells: (_context, host) => (host.notify("Synced"), host.notify("Half of it", "error"), host.notify(3 as never, "other" as never)),
    // The kit already shows the refusal of an Operation it tracks: no second toast.
    tracked: () => trackOperation("Sync", () => fetch("/demo/refused", { method: "POST" }).then(async (r) => { throw new Error((await r.json()).sentence); })),
  };
  serveExtensions(daemon, [anExtension("demo", Object.keys(bundle).map((id) => at("run/item/menu", "action", id, { label: `Do ${id}` })))], { demo: bundle });
  render(<Screen />);
  await settle();
  const said: unknown[] = [];
  for (const id of Object.keys(bundle)) {
    await openMenu();
    fireEvent.click(screen.getByTestId(`extension-action-demo:${id}`));
    await settle();
    said.push([id, toasts()]);
    resetToasts();
    await settle(300);
  }
  expect(said).toEqual([
    ["throws", ["error: “Do throws” failed: it broke"]],
    ["rejects", ["error: “Do rejects” failed: just a word"]],
    ["tells", ["info: Synced", "error: Half of it", "info: 3"]],
    ["tracked", ["error: Sync failed: You can't sync this."]],
  ]);
});

it("a command opens New Run with what it gives, cleaned, under its own extension's name", async () => {
  expect([extensionUiModule.openNewRun, openNewRun({ name: "x" }), openNewRunAgain({ name: "x" })]).toEqual([openNewRun, false, false]);
  const opened = vi.fn<(prefill: unknown, pipeline?: string) => boolean>(() => true);
  const stop = registerNewRunOpener(opened);
  const whole = { project: "p1", repositories: ["/r/a", "/r/b"], name: "A name", input: "A prompt", origin: "From Project · T-1", extension: "test", data: { key: 1 } };
  const host = commandHost("demo");
  const asked: [string, () => boolean][] = [
    ["whole", () => openNewRun(whole)],
    ["nothing", () => openNewRun()],
    ["an empty one", () => openNewRun({})],
    ["a command, whatever name it gives", () => host.openNewRun({ name: "n", data: [1], extension: "other" } as never)],
    ["a command with nothing", () => host.openNewRun()],
    ["« Start again »", () => openNewRunAgain({ project: "p1", input: "A prompt" }, "pipe-1")],
    ["« Start again », of a pipeline that is gone", () => openNewRunAgain({}, null)],
  ];
  const got = asked.map(([what, ask]) => (opened.mockClear(), [what, ask(), ...opened.mock.calls]));
  const second = vi.fn(() => false); // open already
  const other = registerNewRunOpener(second);
  stop(); // a former screen that goes does not take the new one's place away
  got.push(["while it is open", openNewRun(whole)]);
  other();
  got.push(["once the app is gone", openNewRun(whole)]);
  expect(second).toHaveBeenCalledOnce();
  expect(got).toEqual([
    ["whole", true, [{ project: "p1", repositories: ["/r/a", "/r/b"], name: "A name", input: "A prompt", origin: "From Project · T-1", extension: "test", data: { key: 1 } }]],
    ["nothing", true, [undefined]],
    ["an empty one", true, [undefined]],
    ["a command, whatever name it gives", true, [{ name: "n", extension: "demo", data: [1] }]],
    ["a command with nothing", true, [undefined]],
    ["« Start again »", true, [{ project: "p1", input: "A prompt" }, "pipe-1"]],
    ["« Start again », of a pipeline that is gone", true, [{}, undefined]],
    ["while it is open", false],
    ["once the app is gone", false],
  ]);
  const clean = (raw: unknown) => cleanPrefill(raw) ?? "nothing";
  const cleaned = {
    "wrong types": clean({ project: 3, repositories: ["/r/a", "", 4, " /r/b "], name: "", input: "go", extra: true }),
    "blank texts": clean({ project: " ", name: "  ", input: "\n", origin: " " }),
    "one thing": clean({ input: "go" }),
    "an origin": clean({ name: "n", origin: "  From Project · T-1 " }),
    "data nobody claims": clean({ data: { key: 1 } }),
    "an extension without data": clean({ extension: "test" }),
    "a zero is data": clean({ extension: "test", data: 0 }),
    "null": clean(null),
    "a text": clean("p1"),
  };
  expect(cleaned).toEqual({
    "wrong types": { repositories: ["/r/a", "/r/b"], input: "go" },
    "blank texts": "nothing",
    "one thing": { input: "go" },
    "an origin": { name: "n", origin: "From Project · T-1" },
    "data nobody claims": "nothing",
    "an extension without data": "nothing",
    "a zero is data": { extension: "test", data: 0 },
    null: "nothing",
    "a text": "nothing",
  });
});

it("a command opens the Settings on a category it knows, closing the panel it was pressed in (API 0.61)", async () => {
  const host = commandHost("demo");
  expect([extensionUiModule.openSettings, openSettings({ category: "general" })]).toEqual([openSettings, false]);
  const opened = vi.fn();
  const stop = registerSettingsOpener(opened);
  useTopbarPanels.setState({ open: "demo:inbox" });
  const ask = (target: unknown, open = openSettings) => (opened.mockClear(), [open(target as OpenSettingsTarget), ...opened.mock.calls.flat(), useTopbarPanels.getState().open]);
  expect([ask({ category: "foo" }), ask(null), ask("general"), ask({ category: "agents", section: "" }), ask({ category: "extensions", section: "demo:settings" }), ask({ category: "system", section: 3 }, (target) => host.openSettings(target))]).toEqual([
    [false, "demo:inbox"],
    [false, "demo:inbox"],
    [false, "demo:inbox"],
    [true, { category: "agents" }, null],
    [true, { category: "extensions", section: "demo:settings" }, null],
    [true, { category: "system" }, null],
  ]);
  const known = [...SETTINGS_CATEGORIES.map((c) => c.id), "extensions"].filter((category) => ask({ category })[0]);
  expect(known).toEqual(["general", "appearance", "notifications", "agents", "sandbox", "projects", "telemetry", "system", "diagnostics", "extensions"]);
  stop();
  expect(ask({ category: "general" })).toEqual([false, null]);
});

it("a command follows a link of the app", () => {
  const leave = registerPageHost();
  commandHost("demo").open("#/runs/r1/nodes/design");
  expect(window.location.hash).toBe("#/runs/r1/nodes/design");
  leave();
});
