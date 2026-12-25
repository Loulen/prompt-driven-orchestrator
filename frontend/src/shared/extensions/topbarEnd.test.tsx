/** The extensions' icons of the top bar: their counters, their panels, their commands (API 0.19 to 0.61). */
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import TopBar from "../../app/TopBar";
import { useDaemonSocket } from "../../run/store/useDaemonSocket";
import { fakeDaemon, settle, Status } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { toast } from "../ui/kit";
import { resetToasts } from "../ui/toast";
import Toaster from "../ui/Toaster";
import { commandHost } from "./commands";
import type { CommandContext, PanelProps } from "./contract";
import { closePage, resetPages, usePages } from "./deepLink";
import ExtensionContextProvider from "./ExtensionContextProvider";
import ExtensionTopbarEnd from "./ExtensionTopbarEnd";
import { resetExtensions } from "./store";
import { openPanel, resetTopbarPanels } from "./topbarPanels";
import { extensionUiModule } from "./uiModule";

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
  resetPages();
  resetTopbarPanels();
  resetToasts();
  window.history.replaceState(null, "", "/");
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A panel with three notes, each deleted with an « Undo » in a toast. */
function Inbox({ close, context, extension }: PanelProps) {
  const [notes, setNotes] = useState(["one", "two"]);
  const remove = (note: string) => {
    setNotes((all) => all.filter((n) => n !== note));
    toast(`${note} deleted`, "info", { actionLabel: "Undo", onAction: () => setNotes((all) => [...all, note]) });
  };
  return (
    <div>
      {`${extension.name} at ${context.location}`}
      {notes.map((note) => <button key={note} onClick={() => remove(note)}>{note}</button>)}
      <button onClick={close}>Follow</button>
    </div>
  );
}
const bundle = {
  Inbox,
  Empty: () => <p>nothing here</p>,
  Board: () => <p>the board</p>,
  sync: (context: CommandContext) => void called.push(context),
};
const inbox = (more: object = {}) => at("topbar/end", "panel", "inbox", { label: "Inbox", component: "Inbox", ...more });
const board = (more: object = {}) => at("topbar/end", "page", "board", { label: "Board", component: "Board", ...more });
const sync = (more: object = {}) => at("topbar/end", "action", "sync", { label: "Sync", ...more });

/** The app holds the stream of events open. */
const Stream = () => (useDaemonSocket(), null);
async function open(contributions: ReturnType<typeof at>[], run: object | null = null) {
  serveExtensions(daemon, [anExtension("demo", contributions), anExtension("other", [at("topbar/end", "page", "theirs")])], { demo: bundle, other: { theirs: () => null } });
  // The same lists from one drawing to the next: only the Run selected moves.
  const none: never[] = [];
  const app = (selected: object | null) => (
    <ExtensionContextProvider selectedRun={selected as never} runs={none} projects={none}>
      <Stream />
      <button>Elsewhere</button>
      <ExtensionTopbarEnd />
      <Toaster />
    </ExtensionContextProvider>
  );
  const view = render(app(run));
  await settle();
  return (next: object | null) => view.rerender(app(next));
}
const icon = (id: string) => screen.getByTestId(`extension-topbar-end-${id}`);
/** Each icon of the bar: its name, `(its badge)`, `!` in the accent, `•` for the dot, then what it opened. */
const bar = () =>
  [...screen.getByTestId("extension-topbar-end").querySelectorAll("button")].map((button) => {
    const badge = button.querySelector(".d-icon__badge");
    const count = badge ? ` (${badge.hasAttribute("data-overflow") ? "•" : ""}${badge.textContent}${badge.hasAttribute("data-accent") ? "!" : ""})` : "";
    const state = button.getAttribute("aria-expanded") === "true" ? " open" : button.getAttribute("aria-pressed") === "true" ? " on" : "";
    return `${button.getAttribute("aria-label")}${count}${state}`;
  });
const panel = () => screen.queryByRole("dialog")?.textContent ?? "closed";
const focus = () => {
  const on = document.activeElement!;
  return on === document.body ? "nowhere" : `${on.getAttribute("role") ?? "button"} ${on.getAttribute("aria-label") ?? on.textContent}`;
};
async function hint(of: HTMLElement) {
  fireEvent.pointerEnter(of);
  fireEvent.pointerMove(of);
  await settle(300);
  const said = [...(screen.queryByRole("tooltip")?.querySelectorAll(".d-tip > span") ?? [])].map((s) => s.textContent).join(" | ");
  fireEvent.pointerLeave(of);
  return said;
}

/** Other drawings at each run: the page keeps those it has loaded. */
let turn = 0;

it("the icons sit before the app's own, in the order they were declared, and none is added without extension", async () => {
  const names = () => [...document.querySelectorAll(".sh-tb__end button")].map((b) => b.getAttribute("aria-label"));
  const own = ["Stats", "Dark mode", "Settings"];
  render(<TopBar onOpenSettings={() => {}} onOpenStats={() => {}} />);
  daemon.on("GET /ext", []);
  await settle();
  expect([names(), document.querySelector(".sh-tb__ext"), document.querySelector(".sh-tb__nav")]).toEqual([own, null, null]);
  cleanup();
  resetExtensions();
  const drawings: string[] = [];
  vi.stubGlobal("Image", class { set src(url: string) { drawings.push(url); } });
  const drawn = (name: string) => ({ icon: `/${name}-${turn}.svg` });
  turn += 1;
  const gone = [sync({ id: "gone", command: "gone" }), board({ id: "nope", component: "Nope" })]; // its bundle does not export them
  serveExtensions(
    daemon,
    [anExtension("demo", [inbox(drawn("inbox")), at("topbar/start", "page", "home", { label: "Home", component: "Board" }), ...gone, sync()], { commands: ["gone", "sync"].map((id) => ({ id, title: id, export: id, ...drawn(id) })) }), anExtension("other", [board(drawn("board"))])],
    { demo: bundle, other: bundle },
  );
  render(<TopBar onOpenSettings={() => {}} onOpenStats={() => {}} />);
  await settle();
  expect([names(), document.querySelector(".sh-tb__nav")?.textContent]).toEqual([["Inbox", "Sync", "Board", ...own], "Home"]);
  expect(drawings).toEqual(["inbox", "sync", "board"].map((name) => `/${name}-${turn}.svg`));
});

it("a counter is read once and at each event of its own extension, a burst for one read, and is a dot past 99", async () => {
  const counter = "/ext/demo/count";
  daemon.on("GET /ext/demo/waiting", { count: 2, accent: false });
  daemon.on("GET /ext/demo/late", { count: 1, accent: true });
  await open([inbox({ counter }), sync({ counter: "/ext/demo/waiting" }), board({ counter: "/ext/demo/late" }), at("topbar/end", "panel", "empty", { label: "Empty", component: "Empty", counter: "/ext/demo/broken" })]);
  const reads = () => daemon.asked(/count/).length;
  const got: unknown[] = [];
  const step = async (answer: unknown, ...events: object[]) => {
    daemon.on(`GET ${counter}`, answer);
    const before = reads();
    for (const event of events) await daemon.emit(event);
    await settle(149);
    const early = reads() - before;
    await settle(1);
    got.push([bar()[0], early, reads() - before, await hint(icon("demo:inbox"))]);
  };
  await settle(500); // the stream opens, which reads again
  const mine = { type: "extension_event", extension: "demo" };
  await step({ count: 3, accent: false, detail: "3 notes for you" }, mine);
  await step({ count: 4, accent: true, detail: null }, { type: "hosted_session_changed", session: { id: "s", extension: "demo" } });
  await step({ count: 99, accent: false, detail: "2 waiting" }, { type: "hosted_session_forgotten", session: { id: "s", extension: "demo" } });
  await step({ count: 100, accent: false }, { type: "hosted_live_artifacts_changed", extension: "demo", id: "s", artifacts: [] });
  await step({ count: 1000, accent: true, detail: "1 waiting" }, { type: "resync" });
  await step({ count: 5 }, mine, mine, mine);
  await step({ count: 6 }, { ...mine, extension: "other" }, { type: "hosted_session_changed", session: { id: "s", extension: "other" } }, { type: "pipeline_changed" });
  await step({ count: 0 }, mine);
  await step({ count: 7 }, mine);
  await step({ count: 1 }, mine);
  await step(new Status(500), mine);
  expect(got).toEqual([
    ["Inbox, 3 (3)", 0, 1, "Inbox | 3 notes for you"],
    ["Inbox, 4 (4!)", 0, 1, "Inbox"],
    ["Inbox, 99 (99)", 0, 1, "Inbox | 2 waiting"],
    ["Inbox, 100 (•)", 0, 1, "Inbox | 100"],
    ["Inbox, 1000 (•!)", 0, 1, "Inbox | 1000 · 1 waiting"],
    ["Inbox, 5 (5)", 0, 1, "Inbox"],
    ["Inbox, 5 (5)", 0, 0, "Inbox"],
    ["Inbox", 0, 1, "Inbox"],
    ["Inbox, 7 (7)", 0, 1, "Inbox"],
    ["Inbox, 1 (1)", 0, 1, "Inbox"],
    ["Inbox", 0, 1, "Inbox"],
  ]);
  // An action and a page have theirs too; one that cannot be read shows nothing.
  expect(bar()).toEqual(["Inbox", "Sync, 2 (2)", "Board, 1 (1!)", "Empty", "theirs"]);
});

it("a panel opens under its icon with the focus inside, and closes on the icon, Escape, a click outside or by itself", async () => {
  await open([inbox(), at("topbar/end", "panel", "empty", { label: "Empty", component: "Empty" })]);
  const got: unknown[] = [];
  const step = async (gesture: () => unknown) => {
    gesture();
    await settle(20);
    got.push([panel(), bar().slice(0, 2).join(), focus()]);
  };
  const press = (name: string) => () => {
    const button = screen.getByRole("button", { name });
    fireEvent.pointerDown(button);
    fireEvent.click(button);
  };
  await step(press("Inbox"));
  await step(press("one"));
  await step(press("Undo"));
  await step(() => fireEvent.keyDown(document.activeElement!, { key: "Escape" }));
  await step(press("Inbox"));
  await step(press("Inbox"));
  await step(press("Inbox"));
  await step(press("Empty"));
  await step(press("Elsewhere"));
  await step(press("Inbox"));
  await step(press("Follow"));
  expect(got).toEqual([
    ["Demo at topbar/endonetwoFollow", "Inbox open,Empty", "button one"],
    ["Demo at topbar/endtwoFollow", "Inbox open,Empty", "nowhere"],
    ["Demo at topbar/endtwooneFollow", "Inbox open,Empty", "nowhere"],
    ["closed", "Inbox,Empty", "button Inbox"],
    ["Demo at topbar/endonetwoFollow", "Inbox open,Empty", "button one"],
    ["closed", "Inbox,Empty", "nowhere"],
    ["Demo at topbar/endonetwoFollow", "Inbox open,Empty", "button one"],
    ["nothing here", "Inbox,Empty open", "dialog Empty"],
    ["closed", "Inbox,Empty", "nowhere"],
    ["Demo at topbar/endonetwoFollow", "Inbox open,Empty", "button one"],
    ["closed", "Inbox,Empty", "nowhere"],
  ]);
});

it("an icon calls its command with what is on screen, shown only while its `when` holds", async () => {
  const select = await open([sync({ when: { has: "run" } }), sync({ id: "late", label: "Late", command: "sync", when: { eq: ["run.status", "archived"] } })]);
  const got = [bar()];
  const run = { run_id: "r1", pipeline_name: "ship", status: "running", name: "Add a cart", attributes: { "demo/size": "S" } };
  select(run);
  got.push(bar());
  fireEvent.click(icon("demo:sync"));
  await settle();
  select({ ...run, status: "archived" });
  got.push(bar());
  expect([got, called]).toEqual([
    [["theirs"], ["Sync", "theirs"], ["Sync", "Late", "theirs"]],
    [
      {
        run: { id: "r1", name: "Add a cart", pipeline: "ship", status: "running", attributes: { "demo/size": "S" } },
        project: null,
        location: "topbar/end",
        extension: { id: "demo", name: "Demo" },
        contribution: "sync",
      },
    ],
  ]);
});

it("an extension opens its panel or its page by itself, one that is on screen, and never closes it (API 0.61)", async () => {
  await open([inbox(), board(), sync(), inbox({ id: "hidden", when: { has: "run" } })]);
  expect(extensionUiModule.openPanel).toBe(openPanel);
  const got: unknown[] = [];
  const step = async (key: unknown, ask: (key: never) => boolean = openPanel) => {
    let answer: unknown;
    act(() => void (answer = ask(key as never)));
    await settle(40);
    got.push([key, answer, panel(), usePages.getState().open?.key ?? "no page", focus()]);
  };
  for (const key of ["demo:nope", "demo:sync", "demo:hidden", undefined, "demo:inbox"]) await step(key);
  screen.getByRole("button", { name: "Follow" }).focus();
  await step("demo:inbox"); // open already: it takes the focus again
  fireEvent.pointerDown(document.body);
  await step("demo:board");
  await step("demo:board"); // open already: it stays
  act(closePage);
  await step("inbox", commandHost("demo").openPanel);
  await step("inbox", commandHost("other").openPanel);
  await step(3, commandHost("demo").openPanel);
  cleanup(); // no bar on screen: nothing to open
  await step("demo:inbox");
  expect(got).toEqual([
    ["demo:nope", false, "closed", "no page", "nowhere"],
    ["demo:sync", false, "closed", "no page", "nowhere"],
    ["demo:hidden", false, "closed", "no page", "nowhere"],
    [undefined, false, "closed", "no page", "nowhere"],
    ["demo:inbox", true, "Demo at topbar/endonetwoFollow", "no page", "button one"],
    ["demo:inbox", true, "Demo at topbar/endonetwoFollow", "no page", "button one"],
    ["demo:board", true, "closed", "demo:board", "nowhere"],
    ["demo:board", true, "closed", "demo:board", "nowhere"],
    ["inbox", true, "Demo at topbar/endonetwoFollow", "no page", "button one"],
    ["inbox", false, "Demo at topbar/endonetwoFollow", "no page", "button one"],
    [3, false, "Demo at topbar/endonetwoFollow", "no page", "button one"],
    ["demo:inbox", false, "closed", "no page", "nowhere"],
  ]);
  expect(called).toEqual([]);
});
