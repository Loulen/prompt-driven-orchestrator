import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { installAgrandirShortcut } from "../shared/lib/agrandirShortcut";
import { foreground } from "../shared/lib/foreground";
import type { SupportChange } from "../shared/generated/SupportChange";
import type { SupportStatusResponse } from "../shared/generated/SupportStatusResponse";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { clickBackdrop } from "../test/clickBackdrop";
import { fakeDaemon, later, refused, settle, Status, type FakeDaemon } from "../test/daemon";
import { seen } from "../test/seen";
import { layTerminalsOut } from "../test/terminals";
import SupportAgent from "./components/support/SupportAgent";
import SupportAgentEntry from "./components/support/SupportAgentEntry";
import { useSupportAgent } from "./store/supportAgentStore";

const S = "pdo-support-operator";
const NOW = Date.parse("2027-01-15T08:00:00Z");
const at = (seconds: number) => new Date(NOW + seconds * 1000).toISOString();
const profile = (id: string, name: string, harness: string, model: string | null = null) => ({ id, name, harness, model, effort: null });
const harness = (name: string, installed: boolean) => ({ name, source: "builtin", installed, models: [], efforts: [], has_effort: true, version: null });
const closed: SupportStatusResponse = {
  session: S,
  alive: false,
  agent: null,
  last_choice: { mode: "profile", profile_id: "deep" },
  last_input_at: null,
  last_output_at: null,
  still_there: null,
};
const live: SupportStatusResponse = {
  ...closed,
  alive: true,
  agent: { choice: { mode: "profile", profile_id: "deep" }, label: "Deep", harness: "claude", model: "opus", effort: "high", opened_at: at(-60) },
  last_output_at: at(-5),
};

let daemon: FakeDaemon;
/** The agent as the daemon knows it. */
let agent: SupportStatusResponse;

beforeEach(() => {
  agent = closed;
  const becomes = (next: SupportStatusResponse) => () => (agent = next);
  daemon = fakeDaemon({
    "GET /sessions/support": () => agent,
    "POST /sessions/support": becomes(live),
    "POST /sessions/support/ask": becomes(live),
    "POST /sessions/support/keep": becomes(live),
    "DELETE /sessions/support": becomes(closed),
    [`GET /sessions/${S}/terminal-zoom`]: { zoom: 100, hosted: false },
    "GET /settings": { default_harness: { effective: "claude" }, harness_descriptors: { path: null, names: [], harnesses: [harness("claude", true), harness("copilot", false)], rejected: [], reason: null } },
    "GET /settings/agent-profiles": { profiles: [profile("default", "Default", "claude"), profile("deep", "Deep", "claude", "opus"), profile("gpt", "Copilot GPT", "copilot", "gpt-5.1")] },
    "GET /actors/me/agent-default": { profile_id: null },
  });
  vi.setSystemTime(NOW);
  layTerminalsOut();
});
afterEach(() => {
  cleanup();
  expect(daemon.unknown).toEqual([]);
  useSupportAgent.setState(useSupportAgent.getInitialState());
  resetToasts();
  localStorage.clear();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const settled = async () => (await settle(20), settle(20));
/** The app's status bar and the support agent, as a page that loads. */
async function open(state: SupportStatusResponse = closed) {
  agent = state;
  const view = render(
    <>
      <SupportAgentEntry />
      <SupportAgent />
      <Toaster />
    </>,
  );
  await settled();
  return view;
}
function look() {
  const copy = document.body.cloneNode(true) as HTMLElement;
  for (const cells of copy.querySelectorAll(".xterm")) cells.remove();
  return seen(copy);
}
const button = (name: RegExp | string) => screen.getByRole("button", { name });
const press = async (name: RegExp | string) => (fireEvent.click(button(name)), settled());
const question = () => screen.getByRole("textbox", { name: "Question" }) as HTMLTextAreaElement;
const type = (value: string) => fireEvent.change(question(), { target: { value } });
const key = async (el: Element, name: string, init: KeyboardEventInit = {}) => (fireEvent.keyDown(el, { key: name, ...init }), settled());
/** What the daemon says of an agent on `/ws`, through the app. */
const changed = async (change: SupportChange, session = S) => (act(() => useSupportAgent.getState().changed(session, change)), settled());
const sent = () => daemon.asked(/^(POST|DELETE)/);

const ASK = "[<circle-question-mark> Ask the support agent]";
const LOGO = "[<icon> Support agent]";
/** The window: the agent it shows, the question typed, what its foot says. */
const FORM = (agent: string, asked: string, ...foot: string[]) => [
  "<circle-question-mark>",
  "Open support agent",
  "[100%] [<maximize2> Expand] [<x> Close]",
  ...(agent.startsWith("[") ? ["Agent", agent] : [`Agent ${agent}`]),
  "Question",
  `{Optional: ask it now, or open it and ask later: ${asked || "(Optional: ask it now, or open it and ask later)"}}`,
  ...foot,
];
const DEEP = "[<icon> Deep claude · opus · — <chevron-down>]";
const TERMINAL =
  `<icon> Support agent claude · opus ${S} connected [off <copy> Copy selection] [<minimize2> Collapse terminal] ` +
  "[<external-link> Detach to OS terminal] [<power>End session]";

it("opened from the status bar on the last choice, asked, minimized, brought back, ended", async () => {
  await open();
  expect(look()).toEqual([ASK]);
  await press("Ask the support agent");
  const LAST = "Enter: open with the last choice";
  expect(look()).toEqual([ASK, ...FORM(DEEP, "", LAST, "[Cancel] [Open]")]);
  // Each label above its field: the stacked layout, not the settings' side by side one.
  expect([...document.querySelectorAll(".sa-form__field > :first-child")].map((label) => label.textContent)).toEqual(["Agent", "Question"]);
  await press("Cancel");
  expect(look()).toEqual([ASK]);
  await press("Ask the support agent");
  fireEvent(screen.getByTestId("support-agent-dialog"), new Event("cancel", { cancelable: true })); // Escape, as the browser tells a dialog
  await settled();
  expect(look()).toEqual([ASK]);

  // Only what runs here is offered, and no « Inherit ».
  await press("Ask the support agent");
  fireEvent.click(screen.getByTestId("support-agent-choice"));
  await settled();
  expect(look().slice(4)).toEqual([
    "Agent",
    "[<icon> Deep claude · opus · — <chevron-down>]",
    "Question",
    "{Optional: ask it now, or open it and ask later: (Optional: ask it now, or open it and ask later)}",
    "Enter: open with the last choice",
    "[Cancel] [Open]",
    "Profiles",
    "[<icon> Default claude · — · —] [on <check> <icon> Deep claude · opus · —]",
    "[<sliders-horizontal> Custom…]",
  ]);
  await press("Custom…");
  fireEvent.click(screen.getByRole("button", { name: /^Harness|claude/ }));
  await settled();
  expect(look().slice(-12)).toEqual([
    "{Optional: ask it now, or open it and ask later: (Optional: ask it now, or open it and ask later)}",
    "Enter: open with the last choice",
    "[Cancel] [Open]",
    "[<chevron-left> Custom combination]",
    "Harness [claude <chevron-down>]",
    "Model {type a model id…: opus}",
    "Effort",
    "[on Default]",
    "[Apply]",
    "[Choose a harness]",
    "Built-in: embedded harnesses",
    "[<check> claude]",
  ]);
  await press("Custom combination");
  await press(/Default/);
  type("  why?  ");
  expect(look()).toEqual([ASK, ...FORM("[<icon> Default claude · — · — <chevron-down>]", "why? ", "Enter: open with the agent shown", "[Cancel] [Ask]")]);

  // One gesture at a time.
  const answer = later(live);
  daemon.on("POST /sessions/support", answer.answer);
  await press("Ask");
  await key(question(), "Enter");
  expect(look().at(-1)).toBe("[Cancel] [off Ask]");
  answer.release();
  await settled();
  expect(sent()).toEqual(['POST /sessions/support {"choice":{"mode":"profile","profile_id":"default"},"replace":false,"question":"why?"}']);
  expect(look()).toEqual([LOGO, TERMINAL]);
  expect(screen.getByRole("dialog", { name: "Support agent" })).toBeInTheDocument();
  expect(daemon.socket(`/sessions/${S}/pty`).received).toHaveLength(1);
  expect(document.activeElement).toHaveClass("xterm-helper-textarea");

  // Minimized by its button, Escape out of the terminal, or its backdrop: the agent goes on.
  const minimize = [
    () => press("Collapse terminal"),
    () => ((document.activeElement as HTMLElement).blur(), key(document.body, "Escape")),
    async () => clickBackdrop(screen.getByTestId("support-agent-backdrop")),
  ];
  for (const gesture of minimize) {
    await gesture();
    expect(look()).toEqual([LOGO]);
    await press("Support agent");
    expect(look()).toEqual([LOGO, TERMINAL]);
  }
  await key(document.activeElement!, "Escape");
  expect(look()).toEqual([LOGO, TERMINAL]);
  expect(sent()).toHaveLength(1);

  const ending = later(closed);
  daemon.on("DELETE /sessions/support", ending.answer);
  await press("End session");
  expect(look()).toEqual([LOGO, TERMINAL.replace("[<power>End", "[off <power>End")]);
  ending.release();
  await settled();
  expect([look(), sent().at(-1)]).toEqual([[ASK], "DELETE /sessions/support"]);
  // Opened again from another tab, it stays minimized in this one.
  agent = live;
  await changed({ change: "opened" });
  expect(look()).toEqual([LOGO]);
});

it("the question field: focused at its end, Enter asks, Shift+Enter does not, Ctrl+Enter asks once (CORE-536)", async () => {
  await open();
  const asks = async (name: string, init: KeyboardEventInit = {}) => {
    act(() => useSupportAgent.getState().showDialog("/pipeline-doctor "));
    await settled();
    const before = sent().length;
    const { selectionStart, selectionEnd, value } = question();
    expect([document.activeElement === question(), selectionStart, selectionEnd]).toEqual([true, value.length, value.length]);
    // The caret is placed once: the person's own stays.
    question().setSelectionRange(3, 3);
    fireEvent.blur(question());
    fireEvent.focus(question());
    expect(question().selectionStart).toBe(3);
    await key(question(), name, init);
    const asked = sent().length - before;
    const left = !!screen.queryByTestId("support-agent-dialog");
    if (left) await press("Close");
    act(() => useSupportAgent.setState({ status: closed, expanded: false }));
    return `${asked} asked, ${left ? "still open" : "closed"}`;
  };
  expect({
    Enter: await asks("Enter"),
    "Shift+Enter": await asks("Enter", { shiftKey: true }),
    "Ctrl+Enter": await asks("Enter", { ctrlKey: true }),
    "Enter of an IME": await asks("Enter", { isComposing: true }),
    a: await asks("a"),
  }).toEqual({
    Enter: "1 asked, closed",
    "Shift+Enter": "0 asked, still open",
    "Ctrl+Enter": "1 asked, closed",
    "Enter of an IME": "0 asked, still open",
    a: "0 asked, still open",
  });
});

it("with an agent open, the window warns that another ends it, and offers the open one", async () => {
  await open(live);
  const window = async (asked: string) => {
    act(() => useSupportAgent.getState().showDialog(asked));
    await settled();
  };
  await window("how do I create a Trigger?");
  const WARNING = "<triangle-alert> claude is open Opening Deep ends its conversation.";
  const [first, ...form] = FORM(DEEP, "how do I create a Trigger?", "[Cancel] [Ask claude instead] [Close claude and open]");
  expect(look()).toEqual([LOGO, first, ...form.slice(0, 2), WARNING, ...form.slice(2)]);
  expect(screen.getByRole("status")).toHaveTextContent("Opening Deep ends its conversation.");
  const asked = later(live);
  daemon.on("POST /sessions/support/ask", asked.answer);
  await press("Ask claude instead");
  expect(look().at(-1)).toBe("[Cancel] [off Ask claude instead] [off Close claude and open]");
  asked.release();
  await settled();
  expect([look(), sent()]).toEqual([[LOGO, TERMINAL], ['POST /sessions/support/ask {"question":"how do I create a Trigger?"}']]);

  await press("Collapse terminal");
  await window("  ");
  expect(look().at(-1)).toBe("[Cancel] [Back to claude] [Close claude and open]");
  await press("Back to claude");
  expect([look(), sent().length]).toEqual([[LOGO, TERMINAL], 1]);
  await window("hi");
  await press("Close claude and open");
  expect([look(), sent().at(-1)]).toEqual([[LOGO, TERMINAL], 'POST /sessions/support {"choice":{"mode":"profile","profile_id":"deep"},"replace":true,"question":"hi"}']);
});

it("a refused gesture is said, and the window keeps what was typed", async () => {
  await open();
  const said = (label: string, why: string) => `<circle-alert> ${label} failed: ${why} [<x> Dismiss]`;
  const NO = "Support agents are off here.";
  for (const call of ["POST /sessions/support", "POST /sessions/support/ask", "POST /sessions/support/keep", "DELETE /sessions/support"]) daemon.on(call, refused(NO));
  act(() => useSupportAgent.getState().showDialog("why?"));
  await settled();
  await press("Ask");
  const form = [ASK, ...FORM(DEEP, "why?", "Enter: open with the last choice", "[Cancel] [Ask]")];
  expect(look().slice(0, form.length + 1)).toEqual([...form, said("Open support agent", NO)]);
  await press("Cancel");
  act(resetToasts);

  // The agent that closed meanwhile: its state is read again.
  agent = live;
  await changed({ change: "opened" });
  act(() => useSupportAgent.getState().showDialog("why?"));
  await settled();
  agent = closed;
  await press("Ask claude instead");
  expect(look().slice(0, form.length + 1)).toEqual([...form, said("Ask the support agent", NO)]);
  await press("Cancel");
  act(resetToasts);

  // Kept or ended in vain: the question stands, on the time the daemon now gives.
  agent = { ...live, still_there: { closes_at: "", closes_in_secs: 20, idle_timeout_secs: 60 } };
  await changed({ change: "opened" });
  await settle(5_000);
  const ASKED = ["The claude support agent has had no input for 1 min.", "It closes in 0:20.", "[Close now] [Keep]"];
  await press("Keep");
  await settle(1_000);
  expect(look().slice(4, 8)).toEqual([...ASKED, said("Keep", NO)]);
  act(resetToasts);
  await press("Close now");
  expect(look().slice(4, 8)).toEqual([...ASKED, said("End session", NO)]);
  expect(sent()).toHaveLength(4);
});

it("« Still there? » counts down; Keep, Escape and an answer elsewhere keep the agent, Close now ends it", async () => {
  await open(live);
  const idle = () => changed({ change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 1800 });
  const WINDOW = (count: string) => [
    LOGO,
    "<clock>",
    "Still there?",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "The claude support agent has had no input for 30 min.",
    `It closes in ${count}.`,
    "[Close now] [Keep]",
  ];
  await changed({ change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 1800 }, "pdo-support-someone-else");
  expect(look()).toEqual([LOGO]);
  await idle();
  expect(look()).toEqual(WINDOW("0:60"));
  expect(document.activeElement).toBe(button("Keep"));
  await settle(51_000);
  expect(look()).toEqual(WINDOW("0:09"));
  await press("Keep");
  expect([look(), sent()]).toEqual([[LOGO], ["POST /sessions/support/keep"]]);

  await idle();
  await key(screen.getByTestId("support-still-there"), "Escape");
  expect([look(), sent().length]).toEqual([[LOGO], 2]);
  await idle();
  const kept = later(live);
  daemon.on("POST /sessions/support/keep", kept.answer);
  await key(screen.getByTestId("support-still-there"), "Enter", { ctrlKey: true });
  expect([look().at(-1), sent().length]).toEqual(["[off Close now] [off Keep]", 3]);
  kept.release();
  await settled();
  expect(look()).toEqual([LOGO]);
  await idle();
  await changed({ change: "active" });
  expect([look(), sent().length]).toEqual([[LOGO], 3]);
  await idle();
  await press("Close now");
  expect([look(), sent().at(-1)]).toEqual([[ASK], "DELETE /sessions/support"]);
  // An agent the daemon does not describe is asked about all the same.
  agent = { ...live, agent: null };
  await changed({ change: "opened" });
  await idle();
  expect(look()[4]).toBe("The support agent has had no input for 30 min.");
});

it("the agent closes when nobody answers, and says why; the daemon's word lost, it is read again", async () => {
  await open({ ...live, still_there: { closes_at: "", closes_in_secs: 42, idle_timeout_secs: 90 } });
  expect(look().slice(4, 6)).toEqual(["The claude support agent has had no input for 90 s.", "It closes in 0:42."]);
  await settle(42_000 + 9_000);
  expect([look()[5], daemon.asked(/^GET \/sessions\/support$/).length]).toEqual(["It closes in 0:00.", 1]);
  agent = live;
  await settle(2_000);
  expect(look()).toEqual([LOGO]);

  // Closed, its terminal and its question go at once, before anything is read again.
  await press("Support agent");
  await changed({ change: "idle", closes_at: "", closes_in_secs: 60, idle_timeout_secs: 90 });
  agent = closed;
  const read = later(closed);
  daemon.on("GET /sessions/support", read.answer);
  await changed({ change: "closed", idle: true });
  expect(look()[0]).toBe(LOGO);
  expect(look()).toHaveLength(2);
  read.release();
  await settled();
  daemon.on("GET /sessions/support", () => agent);
  expect(look()).toEqual([ASK, "<info> The support agent closed: nobody answered “Still there?” [<x> Dismiss]"]);
  await settle(6000);
  agent = live;
  await changed({ change: "opened" });
  expect(look()).toEqual([LOGO]);
  // Closed without a word from the daemon, then opened elsewhere: its terminal does not come back by itself.
  await press("Support agent");
  agent = closed;
  await changed({ change: "opened" });
  expect(look()).toEqual([ASK]);
  agent = live;
  await changed({ change: "opened" });
  expect(look()).toEqual([LOGO]);
  agent = closed;
  await changed({ change: "closed", idle: false });
  expect(look()).toEqual([ASK]);
});

it("an answer after the minimize lights the dot, until its terminal shows again; a reload keeps it for the same agent", async () => {
  const NEW = "[<icon> Support agent: new answer]";
  const { unmount } = await open(live);
  // Never minimized here: no dot.
  await changed({ change: "answered", last_output_at: at(1) });
  expect(look()).toEqual([LOGO]);
  await press("Support agent");
  await changed({ change: "answered", last_output_at: at(2) });
  await press("Collapse terminal");
  expect(look()).toEqual([LOGO]);
  // Written on screen, told just after the minimize: seen.
  await settle(5_800);
  await changed({ change: "answered", last_output_at: at(3) });
  expect(look()).toEqual([LOGO]);
  await settle(200);
  await changed({ change: "answered", last_output_at: at(30) });
  expect(look()).toEqual([NEW]);
  expect(screen.getByTestId("support-agent-unread")).toBeInTheDocument();
  await press(/new answer/);
  await press("Collapse terminal");
  expect(look()).toEqual([LOGO]);
  unmount();

  const reload = async (state: SupportStatusResponse) => {
    useSupportAgent.setState(useSupportAgent.getInitialState());
    const page = await open(state);
    const shows = look();
    page.unmount();
    return shows;
  };
  const later_ = { ...live, last_output_at: at(90) };
  expect(await reload({ ...live, last_output_at: at(30) })).toEqual([LOGO]);
  expect(await reload(later_)).toEqual([NEW]);
  expect(await reload({ ...later_, agent: { ...live.agent!, opened_at: at(60) } })).toEqual([LOGO]);
  const { unmount: leave } = await open(live);
  await press("Support agent");
  await press("Collapse terminal");
  await changed({ change: "answered", last_output_at: at(120) });
  leave();
  expect(await reload({ ...live, last_output_at: at(120) })).toEqual([LOGO]);
  localStorage.setItem("pdo.supportAgent.seenAnswer", "{not json");
  expect(await reload(later_)).toEqual([LOGO]);
  // A browser that keeps nothing: the dot lives as long as the page.
  vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("disabled");
  });
  useSupportAgent.setState(useSupportAgent.getInitialState());
  await open(live);
  await press("Support agent");
  await press("Collapse terminal");
  await settle(6_000);
  await changed({ change: "answered", last_output_at: at(100) });
  expect(look()).toEqual([NEW]);
});

it("the window waits for what it offers, and says so when nothing is installed", async () => {
  await open({ ...closed, last_choice: null });
  const none = { default_harness: { effective: "claude" }, harness_descriptors: { path: null, names: [], harnesses: [harness("claude", false)], rejected: [], reason: null } };
  const settings = later(none);
  daemon.on("GET /settings", settings.answer);
  daemon.on("GET /settings/agent-profiles", { profiles: [] });
  await press("Ask the support agent");
  type("x");
  await key(question(), "Enter");
  expect(look()).toEqual([ASK, ...FORM("Loading the agents…", "x", "[Cancel] [off Ask]")]);
  settings.release();
  await settled();
  expect(look()).toEqual([ASK, ...FORM("No harness is installed on this machine.", "x", "Enter: open with the agent shown", "[Cancel] [off Ask]")]);
  expect(sent()).toEqual([]);
});

it("a status that cannot be read changes nothing; a word on an agent not read yet reads it", async () => {
  daemon.on("GET /sessions/support", new Status(500));
  daemon.on("GET /settings", new Status(500));
  await open();
  expect(look()).toEqual([ASK]);
  // The window opens all the same, on what it can offer.
  await press("Ask the support agent");
  expect(look()).toEqual([ASK, ...FORM("[<icon> Default claude · — · — <chevron-down>]", "", "Enter: open with the agent shown", "[Cancel] [Open]")]);
  await press("Cancel");
  daemon.on("GET /sessions/support", () => agent);
  agent = live;
  await changed({ change: "active" });
  expect(look()).toEqual([LOGO]);
  daemon.on("GET /sessions/support", new Status(500));
  await changed({ change: "opened" });
  expect(look()).toEqual([LOGO]);
});

it("the Agrandir shortcut neither closes it nor reaches the node's terminal under it (CORE-425)", async () => {
  const [node, app] = [vi.fn(), vi.fn()];
  const undo = [foreground.register({ kind: "target", layer: "terminal", toggle: node }), installAgrandirShortcut()];
  window.addEventListener("keydown", app);
  await open(live);
  await press("Support agent");
  (document.activeElement as HTMLElement).blur();
  await key(document.body, "Enter", { ctrlKey: true, shiftKey: true });
  expect([look(), node.mock.calls, app.mock.calls]).toEqual([[LOGO, TERMINAL], [], []]);
  window.removeEventListener("keydown", app);
  undo.forEach((u) => u());
});
