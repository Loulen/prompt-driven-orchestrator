import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState, type ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { TabProps } from "../shared/extensions/contract";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import { extensionUiModule } from "../shared/extensions/uiModule";
import type { HostedSessionEvent } from "../shared/generated/HostedSessionEvent";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { fakeDaemon, later, refused, settle, Status, type FakeDaemon } from "../test/daemon";
import { hint } from "../test/hands";
import { seen } from "../test/seen";
import { gridOf, layTerminalsOut } from "../test/terminals";
import LiveArtifactsView from "./components/hosted/LiveArtifacts";
import SessionConfigView from "./components/hosted/SessionConfig";
import type { SessionTabContext } from "./components/hosted/SessionTabs";
import type { HostedConfig, HostedLiveArtifact, HostedSession, HostedSessionView } from "./model/hostedSession";

// The bricks as an extension gets them.
const { SessionHeader, SessionActions, SessionWaiting, SessionTabs, SessionInfo, LiveArtifacts, SessionConfig, SessionTerminal, TerminalZoom, useHostedSession, useTerminalZoom } =
  extensionUiModule;

const ID = "pdo-hosted-1a2b3c";
const alice = { kind: "identified", namespace: "test", id: "alice" } as const;
const bob = { kind: "identified", namespace: "test", id: "bob" } as const;
const NOW = Date.parse("2026-10-29T12:00:00Z");
/** `minutes` ago, when the scenario starts. */
const ago = (minutes: number) => new Date(NOW - minutes * 60_000).toISOString();

let daemon: FakeDaemon;
/** What the daemon holds of the session. */
let held: { view: HostedSessionView; events: HostedSessionEvent[]; live: HostedLiveArtifact[] };

beforeEach(() => {
  held = {
    view: {
      id: ID,
      extension: "test",
      key: "demo-agent",
      kind: "agent",
      config: { harness: "claude", model: "opus", effort: "high", prompt: "Fix the tests" },
      folder: { kind: "path", path: "/work/shop" },
      cwd: "/work/shop",
      project: "p1",
      started_by: alice,
      state: "running",
      end_reason: null,
      terminal_zoom: 125,
      created_at: ago(200),
      updated_at: ago(134),
      driving: alice,
    },
    events: [
      { at: ago(135), kind: "opened", by: alice },
      { at: ago(134), kind: "running" },
    ],
    live: [],
  };
  daemon = fakeDaemon({
    [`GET /sessions/${ID}/hosted`]: () => held.view,
    [`GET /sessions/${ID}/events`]: () => held.events,
    [`GET /sessions/${ID}/live`]: () => held.live,
    [`GET /sessions/${ID}/terminal-zoom`]: () => ({ zoom: held.view.terminal_zoom, hosted: true }),
    [`PUT /sessions/${ID}/terminal-zoom`]: ({ body: { zoom } }: { body: { zoom: number } }) => {
      daemon.socket("/ws").say({ type: "hosted_session_changed", session: becomes({ terminal_zoom: zoom }) });
      return { zoom, hosted: true };
    },
    "GET /projects": [{ id: "p1", name: "Shop" }],
    "GET /settings/agent-profiles": { profiles: [] },
    "GET /actors/me/agent-default": { profile_id: null },
    "GET /ext": [],
    "POST /actors/display": ({ body }: { body: { actors: unknown[] } }) => ({ displays: body.actors.map(() => null) }),
    "GET /settings": { default_harness: { effective: "claude" }, harness_descriptors: null },
  });
  vi.setSystemTime(NOW);
});
afterEach(() => {
  cleanup();
  expect(daemon.unknown).toEqual([]);
  resetToasts();
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A gesture's effect on the session: its state, its journal, and what it answers. */
function becomes(over: Partial<HostedSession>, ...events: HostedSessionEvent[]): HostedSession {
  held.view = { ...held.view, updated_at: new Date().toISOString(), ...over };
  held.events = [...held.events, ...events];
  return Object.fromEntries(Object.entries(held.view).filter(([field]) => field !== "driving")) as unknown as HostedSession;
}
/** The same, told on `/ws`. */
const changed = (over: Partial<HostedSession>, ...events: HostedSessionEvent[]) =>
  daemon.emit({ type: "hosted_session_changed", session: becomes(over, ...events) });

const look = (titles = false) => seen(document.body, { titles });

/** The detail as an extension composes it. */
function Detail({ id = ID }: { id?: string }) {
  return (
    <>
      <SessionHeader session={id} context="on the test page" actions={<button>Close</button>} />
      <SessionWaiting session={id} />
      <SessionTabs session={id} details={<SessionInfo session={id} />} />
      <SessionActions session={id}>
        <button>Full screen</button>
      </SessionActions>
      <Toaster />
    </>
  );
}

/** Show `ui`, and let it read. */
async function open(ui: ReactNode) {
  const view = render(ui);
  await settled();
  return { ...view, change: async (next: ReactNode) => (view.rerender(next), settled()) };
}
const settled = async () => (await settle(20), settle(20));
const button = (name: RegExp | string) => screen.getByRole("button", { name });
const press = async (name: RegExp | string) => (fireEvent.click(button(name)), settled());

const HEAD = (state: string, meta: string) => ["<bot>", "demo-agent", `${state} claude [Close]`, `Agent · ${meta} · on the test page`];
const INFO = (driving = "alice (test)", starter = "alice (test)") => [
  "Session",
  "Kind Agent (hosted session)",
  "Folder /work/shop",
  "Project Shop",
  `Started by ${starter}`,
  `Driving ${driving}`,
];
const TERMINATE = "[Full screen] [<square>Terminate]";
const RELAUNCH = "[Full screen] [<rotate-ccw>Relaunch]";
const RUNNING = "<loader-circle> Running";

it("the detail of a hosted session follows it: running, waiting, answered, ended elsewhere, relaunched, forgotten", async () => {
  const view = render(<Detail />);
  expect(look()).toEqual([`${ID} [Close]`, "[on Details] [Events 0]", "[Full screen]"]);
  await settled();
  expect(look(true)).toEqual([
    "<bot>",
    `demo-agent‹demo-agent · ${ID}›`,
    `${RUNNING}‹Running› claude‹Harness› [Close]`,
    "Agent · 2 h 14 min · on the test page",
    "[on Details] [Events 2]",
    "Session",
    "Kind‹Kind› Agent (hosted session)‹Agent (hosted session)›",
    "Folder‹Folder› /work/shop‹/work/shop›",
    "Project‹Project› Shop‹p1›",
    "Started by‹Started by› alice (test)‹Who opened or last relaunched it: it acts on their behalf›",
    "Driving‹Driving› alice (test)‹Whose keystrokes reach its terminal›",
    TERMINATE,
  ]);
  // One subscription for every brick: read once, and once more when the stream opened.
  expect(daemon.asked(new RegExp(`${ID}/hosted`))).toHaveLength(2);

  // How long in its state comes from the journal: a new zoom does not move it, the clock does.
  await settle(30_000);
  await changed({ terminal_zoom: 150 });
  expect(look().slice(0, 4)).toEqual(HEAD(RUNNING, "2 h 14 min"));
  await settle(30_000);
  expect(look()[3]).toBe("Agent · 2 h 15 min · on the test page");

  // Its agent waits. Another session's change is not this one's, nor is a message older than what is known.
  await changed({ state: "awaiting_user", wait_message: "Which DB?" }, { at: ago(-1), kind: "awaiting_user", message: "Which DB?" });
  await daemon.emit({ type: "hosted_session_changed", session: { ...held.view, id: "pdo-hosted-other", state: "ended" } });
  await daemon.emit({ type: "hosted_session_changed", session: { ...held.view, state: "ended", updated_at: ago(10) } });
  expect(look(true)).toEqual([
    "<bot>",
    `demo-agent‹demo-agent · ${ID}›`,
    "<circle-question-mark> Waiting for you‹Which DB?› claude‹Harness› [Close]",
    "Agent · 0 s · on the test page",
    "<circle-question-mark> Waiting for you Which DB?‹Which DB?›",
    "Type your answer in the terminal, then press Enter‹Which DB? · Type your answer in the terminal, then press Enter›",
    ...look(true).slice(6, 13),
    TERMINATE,
  ]);
  await changed({ wait_message: "  " });
  expect(look()).toContain("<circle-question-mark> Waiting for you its agent waits for an answer");
  await changed({ state: "running", wait_message: null }, { at: new Date().toISOString(), kind: "resumed", by: alice });
  expect(look()).toEqual([...HEAD(RUNNING, "0 s"), "[on Details] [Events 4]", ...INFO(), TERMINATE]);

  // It ends while the page is offline: the reopened stream reads everything again.
  daemon.down = true;
  daemon.socket("/ws").end();
  await settle(10_000);
  becomes({ state: "ended", end_reason: "exited" }, { at: new Date().toISOString(), kind: "exited" });
  held.view.driving = null;
  daemon.down = false;
  await settle(30_000);
  expect(look()).toEqual([...HEAD("<circle-arrow-right> Exited", "exited just now"), "[on Details] [Events 5]", ...INFO("Nobody"), RELAUNCH]);
  fireEvent.click(screen.getByText("Events"));
  await settled();
  expect(look().filter((line) => line.startsWith("Exited"))).toEqual(["Exited just now"]);
  fireEvent.click(screen.getByText("Details"));
  await settled();

  const up = later(null);
  daemon.on(`POST /sessions/${ID}/relaunch`, async () => {
    await up.answer();
    return becomes({ state: "running", end_reason: null, started_by: bob }, { at: new Date().toISOString(), kind: "relaunched", by: bob });
  });
  await press("Relaunch");
  expect(look().at(-1)).toBe("[Full screen] [off <rotate-ccw>Relaunch]");
  up.release();
  await settled();
  expect(look()).toEqual([...HEAD(RUNNING, "0 s"), "[on Details] [Events 6]", ...INFO("Nobody", "bob (test)"), TERMINATE]);

  await daemon.emit({ type: "hosted_session_forgotten", session: { id: "pdo-hosted-other", extension: "test" } });
  expect(look()).toContain(TERMINATE);
  await daemon.emit({ type: "hosted_session_forgotten", session: { id: ID, extension: "test" } });
  expect(look()).toEqual([`${ID} [Close]`, "[on Details] [Events 6]", "[Full screen]"]);
  view.unmount();
  expect(daemon.sockets.map((socket) => socket.closedWith)).toEqual([null, 1000]);
});

it("a gesture shows its effect at once, and a read sent before it does not undo it", async () => {
  const { unmount } = await open(<Detail />);
  const slow = later(structuredClone(held.view));
  daemon.on(`GET /sessions/${ID}/hosted`, slow.answer);
  await daemon.emit({ type: "resync" });
  const answer = later(null);
  daemon.on(`POST /sessions/${ID}/terminate`, async () => {
    await answer.answer();
    return becomes({ state: "ended", end_reason: "terminated" }, { at: new Date().toISOString(), kind: "terminated", by: alice });
  });
  await press("Terminate");
  expect(look().at(-1)).toBe("[Full screen] [off <square>Terminate]");
  answer.release();
  await settled();
  const ended = [...HEAD("<circle-arrow-right> Terminated", "terminated just now"), "[on Details] [Events 3]", ...INFO(), RELAUNCH];
  expect(look()).toEqual(ended);
  // The older read still says who drives it now.
  held.view.driving = null;
  slow.release();
  await settled();
  expect(look()).toEqual(ended);
  daemon.on(`GET /sessions/${ID}/hosted`, () => ({ ...held.view, updated_at: ago(500), driving: null }));
  await settle(5000);
  expect(look()).toEqual([...ended.slice(0, -2), "Driving Nobody", RELAUNCH]);
  // The page left, a late answer is nobody's.
  const late = later(held.view);
  daemon.on(`GET /sessions/${ID}/hosted`, late.answer);
  await daemon.emit({ type: "resync" });
  unmount();
  late.release();
  await settled();
});

it("a refused gesture says why under the buttons and in a toast, and only on its own session", async () => {
  daemon.on(`POST /sessions/${ID}/terminate`, refused("Only its owner terminates it."));
  for (const [route, answer] of [["hosted", () => ({ ...held.view, id: "other" })], ["events", []], ["live", []]] as const) daemon.on(`GET /sessions/other/${route}`, answer);
  const { change } = await open(<Detail />);
  await press("Terminate");
  expect(look().slice(-2)).toEqual([`${TERMINATE} Only its owner terminates it.`, "<circle-alert> Terminating session failed: Only its owner terminates it. [<x> Dismiss]"]);
  expect(screen.getAllByRole("alert").map((said) => said.textContent)).toContain("Only its owner terminates it.");
  expect(look().slice(0, 3)).toEqual(HEAD(RUNNING, "").slice(0, 3));
  await change(<Detail id="other" />);
  expect(look().at(-2)).toBe(TERMINATE);
  // A gesture goes to the session shown now.
  daemon.on("POST /sessions/other/terminate", refused("Nor this one."));
  await press("Terminate");
  expect(look().filter((line) => line.startsWith(TERMINATE))).toEqual([`${TERMINATE} Nor this one.`]);
  // Refused once the host has put another session in its place: the toast alone says it.
  await change(<Detail />);
  const slow = later(refused("Too late."));
  daemon.on(`POST /sessions/${ID}/terminate`, slow.answer);
  await press("Terminate");
  await change(<Detail id="other" />);
  slow.release();
  await settled();
  expect(look().filter((line) => /Too late|Terminate\]/.test(line))).toEqual([TERMINATE, "<circle-alert> Terminating session failed: Too late. [<x> Dismiss]"]);
});

it("who drives is read again every 5 s, but not of a session refused or gone, until the stream resyncs", async () => {
  function Probe() {
    const { session, error, loading } = useHostedSession(ID);
    const driver = session?.driving?.kind === "identified" ? session.driving.id : "nobody";
    return <p>{[loading && "loading", error && `${error.status}: ${error.message}`, session ? `driven by ${driver}` : "no session"].filter(Boolean).join(", ")}</p>;
  }
  const { unmount } = render(<Probe />);
  expect(look()).toEqual(["loading, no session"]);
  await settled();
  const reads = () => daemon.asked(/hosted$/).length;
  expect(look()).toEqual(["driven by alice"]);
  held.view.driving = bob;
  await settle(5000);
  expect([look(), reads()]).toEqual([["driven by bob"], 3]);

  for (const [status, answer] of [
    [403, refused("Not yours to read.")],
    [404, new Status(404, { error: "Not yours to read." })],
  ] as const) {
    daemon.on(`GET /sessions/${ID}/hosted`, answer);
    await settle(5000);
    expect(look()).toEqual([`${status}: Not yours to read., no session`]);
    const before = reads();
    await settle(20_000);
    expect(reads()).toBe(before);
    daemon.on(`GET /sessions/${ID}/hosted`, () => held.view);
    await daemon.emit({ type: "resync" });
    await settled();
    expect(look()).toEqual(["driven by bob"]);
  }
  // A breakdown is read again.
  daemon.on(`GET /sessions/${ID}/hosted`, new Status(500, { error: "boom" }));
  await settle(5000);
  expect(look()).toEqual(["500: boom, no session"]);
  daemon.on(`GET /sessions/${ID}/hosted`, () => held.view);
  await settle(5000);
  expect(look()).toEqual(["driven by bob"]);
  // Forgotten, then heard of again: neither its error nor its driver stays.
  await daemon.emit({ type: "hosted_session_forgotten", session: { id: ID, extension: "test" } });
  expect(look()).toEqual(["404: This session was forgotten, no session"]);
  await changed({});
  expect(look()).toEqual(["driven by nobody"]);
  const before = reads();
  unmount();
  await settle(20_000);
  expect(reads()).toBe(before);
  // Refused from the first read: no longer loading.
  daemon.on(`GET /sessions/${ID}/hosted`, refused("Not yours to read."));
  render(<Probe />);
  await settled();
  expect(look()).toEqual(["403: Not yours to read., no session"]);
});

const file = (path: string, size: number, minutesAgo: number): HostedLiveArtifact => ({ path, size, modified_at: ago(minutesAgo) });

it("the live artifacts: the last written first, Markdown rendered and open, the rest on its name, too large or unknown only downloaded", async () => {
  daemon.on(`GET /sessions/${ID}/live/progress.md`, "---\ntitle: x\n---\n# Plan\n\n- [x] reproduce");
  daemon.on(`GET /sessions/${ID}/live/logs/failing%20tests.txt`, "signup.spec.ts");
  await open(<LiveArtifacts session={ID} />);
  expect(look()).toEqual(["Live artifacts 0", "<radio> No live artifact yet"]);

  const tell = async (artifacts: HostedLiveArtifact[] | undefined, id = ID) => {
    await daemon.emit({ type: "hosted_live_artifacts_changed", id, extension: "test", artifacts });
    await settled();
  };
  const files = [file("shots/funnel.png", 84_000, 6), file("logs/failing tests.txt", 262_144, 60), file("a.zip", 10, 60), file("big.log", 262_145, 180)];
  await tell([...files, file("progress.md", 1200, 1)]);
  await tell([], "pdo-hosted-other");
  const rest = (open: string[] = []) => [
    `<file-image> [funnel.png]‹${open.includes("png") ? "Hide" : "Show"} shots/funnel.png› 82.0 KB <download> live/shots/funnel.png · 6 min ago`,
    "<files> [off a.zip]‹a.zip · no preview› 10 B <download> live/a.zip · 1 h ago",
    `<file-text> [failing tests.txt]‹${open.includes("txt") ? "Hide" : "Show"} logs/failing tests.txt› 256.0 KB <download> live/logs/failing tests.txt · 1 h ago`,
    ...(open.includes("txt") ? ["signup.spec.ts"] : []),
    "<files> [off big.log]‹big.log · too large to preview: download it› 256.0 KB <download> live/big.log · 3 h ago",
  ];
  const head = (n: number, updated: string) => `Live artifacts ${n} updated ${updated}`;
  const plan = (size: string, when: string) => `<file-text> [progress.md]‹Hide progress.md› ${size} <download> live/progress.md · ${when}`;
  expect(look(true)).toEqual([head(5, "1 min ago"), plan("1.2 KB", "1 min ago"), "Plan", "{off on } reproduce", ...rest()]);
  expect(screen.getAllByRole("img", { name: "live" })).toHaveLength(5);
  const download = (path: string) => ["href", "download"].map((field) => screen.getByRole("link", { name: `Download ${path}` }).getAttribute(field));
  expect(["progress.md", "shots/funnel.png", "a.zip", "logs/failing tests.txt"].map(download)).toEqual([
    [`/sessions/${ID}/live/progress.md?download`, "progress.md"],
    [`/sessions/${ID}/live/shots/funnel.png?download`, "funnel.png"],
    [`/sessions/${ID}/live/a.zip?download`, "a.zip"],
    [`/sessions/${ID}/live/logs/failing%20tests.txt?download`, "failing tests.txt"],
  ]);
  expect([button("failing tests.txt"), button("a.zip")].map((row) => row.getAttribute("aria-expanded"))).toEqual(["false", null]);

  // Each opens on its name. What a file says is read again when it changes, and only then.
  const text = later("signup.spec.ts");
  daemon.on(`GET /sessions/${ID}/live/logs/failing%20tests.txt`, text.answer);
  await press("failing tests.txt");
  expect(look()).toContain("Loading…");
  text.release();
  await press("funnel.png");
  expect(look(true).slice(4)).toEqual(rest(["png", "txt"]));
  expect(screen.getByRole("img", { name: "funnel.png" })).toHaveAttribute("src", `/sessions/${ID}/live/shots/funnel.png?v=${encodeURIComponent(ago(6))}`);
  daemon.on(`GET /sessions/${ID}/live/progress.md`, "Done");
  await tell([...files, file("progress.md", 1300, 0)]);
  expect(look(true).slice(0, 3)).toEqual([head(5, "just now"), plan("1.3 KB", "just now"), "Done"]);
  await tell([file("progress.md", 1300, 0)]);
  expect(daemon.asked(/live\//).map((line) => line.split("/live/")[1])).toEqual(["progress.md", "logs/failing tests.txt", "progress.md"]);
  daemon.on(`GET /sessions/${ID}/live/progress.md`, new Status(404));
  await tell([file("progress.md", 4, 0), file("notes.txt", 4, 0)].map((f, i) => ({ ...f, modified_at: ago(-1 - i) })));
  expect(look()).toContain("Could not read it");
  // Two writes in a row: the first reading, late, does not cover the second.
  const old = later("The first draft");
  daemon.on(`GET /sessions/${ID}/live/progress.md`, old.answer);
  await tell([{ ...file("progress.md", 4, 0), modified_at: ago(-3) }, file("notes.txt", 4, 0)]);
  daemon.on(`GET /sessions/${ID}/live/progress.md`, "The last word");
  await tell([{ ...file("progress.md", 4, 0), modified_at: ago(-4) }, file("notes.txt", 4, 0)]);
  old.release();
  await settled();
  expect(look()).toContain("The last word");

  // The session over, its files stay.
  await changed({ state: "ended" });
  expect(screen.getAllByRole("img", { name: "kept" })).toHaveLength(2);
  await tell(undefined);
  expect(look()).toEqual(["Live artifacts 0", "<radio> No live artifact yet"]);
  // Those it already had are read with it, and go with it.
  held.live = [file("a.zip", 10, 60)];
  await daemon.emit({ type: "resync" });
  await settled();
  expect(look()[0]).toBe(head(1, "1 h ago"));
  expect(await hint(screen.getByRole("link", { name: "Download a.zip" }))).toEqual(["Download"]);
  await daemon.emit({ type: "hosted_session_forgotten", session: { id: ID, extension: "test" } });
  expect(look()).toEqual(["Live artifacts 0", "<radio> No live artifact yet"]);
  // Handed out as views loaded on demand: a page that shows neither does not load the Markdown.
  expect([LiveArtifacts === LiveArtifactsView, SessionConfig === SessionConfigView]).toEqual([false, false]);
});

it("the configuration of an agent session, for its next relaunch: its agent, its prompt, the draft kept (CORE-125)", async () => {
  daemon.on(`PUT /sessions/${ID}/config`, ({ body }: { body: HostedConfig }) => becomes({ config: body }));
  const field = () => screen.getByRole("textbox", { name: "Initial prompt" }) as HTMLTextAreaElement;
  const type = (value: string) => fireEvent.change(field(), { target: { value } });
  const key = async (name: string, init = {}) => (fireEvent.keyDown(field(), { key: name, ...init }), settled());
  const saved = () => daemon.asked(/^PUT/).slice(-1).map((line) => JSON.parse(line.slice(line.indexOf("{"))) as HostedConfig)[0];
  const ui = (
    <>
      <SessionConfig session={ID} />
      <Toaster />
    </>
  );
  const { unmount } = await open(ui);
  const AGENT = look().slice(1, -2);
  const shows = (prompt: string, ...after: string[]) => expect(look()).toEqual(["Configuration applies at next relaunch", ...AGENT, "Initial prompt", `{Initial prompt: ${prompt}}`, ...after]);
  expect(AGENT.join(" ")).toMatch(/Custom.*claude.*opus.*high/i);
  shows("Fix the tests");

  type("Fix the e2e tests");
  shows("Fix the e2e tests", "[Cancel] [Save]");
  // Another tab of the host, and back: the draft is kept, until cancelled or saved.
  unmount();
  const { change } = await open(ui);
  shows("Fix the e2e tests", "[Cancel] [Save]");
  await press("Cancel");
  shows("Fix the tests");
  await change(<p>another tab</p>);
  await change(ui);
  shows("Fix the tests");
  type("Fix the flaky test");
  await key("Escape");
  shows("Fix the tests");
  type("Fix the flaky test");
  type("Fix the tests");
  shows("Fix the tests");
  await key("Enter", { ctrlKey: true });
  expect(saved()).toBeUndefined();

  type("Fix it");
  await key("Enter");
  expect(saved()).toBeUndefined();
  await key("Enter", { metaKey: true });
  expect(saved()).toEqual({ harness: "claude", model: "opus", effort: "high", prompt: "Fix it" });
  shows("Fix it");
  type("");
  const answer = later(null);
  daemon.on(`PUT /sessions/${ID}/config`, async ({ body }: { body: HostedConfig }) => (await answer.answer(), becomes({ config: body })));
  await press("Save");
  expect([field().disabled, look().at(-1)]).toEqual([true, "[Cancel] [off Save]"]);
  answer.release();
  await settled();
  expect(saved()).toEqual({ harness: "claude", model: "opus", effort: "high", prompt: null });
  shows("(None)");
  expect(field().disabled).toBe(false);

  // Refused: said, and the draft is still there to send again.
  daemon.on(`PUT /sessions/${ID}/config`, refused("Only its owner configures it."));
  type("Again");
  await press("Save");
  shows("Again", "[Cancel] [Save]", "<circle-alert> Saving session configuration failed: Only its owner configures it. [<x> Dismiss]");
  await press("Cancel");

  daemon.on("GET /sessions/shell/hosted", { ...held.view, id: "shell", kind: "shell", config: {}, started_by: null });
  daemon.on("GET /sessions/shell/events", []);
  daemon.on("GET /sessions/shell/live", []);
  await change(<SessionConfig session="shell" />);
  expect(look()).toEqual(["Configuration", "<square-terminal> A shell has no configuration"]);
  await change(<SessionHeader session="shell" />);
  expect(look()).toEqual(["<square-terminal>", "demo-agent", RUNNING, "Shell · 0 s"]);
  await change(<SessionInfo session="shell" />);
  expect(look().slice(1)).toEqual(["Kind Shell (hosted session)", "Folder /work/shop", "Project Shop", "Started by Unknown", "Driving alice (test)"]);
  // Out of any Project, it names none and asks for none.
  daemon.on("GET /sessions/free/hosted", { ...held.view, id: "free", project: null });
  for (const route of ["events", "live"]) daemon.on(`GET /sessions/free/${route}`, []);
  const before = daemon.asked(/projects/).length;
  await change(<SessionInfo key="free" session="free" />);
  expect([look()[3], daemon.asked(/projects/).length - before]).toEqual(["Started by alice (test)", 0]);
});

it("« Inherit » names what the session relaunches on: its Project's agent, else your default, else the instance's (CORE-381)", async () => {
  const profile = (id: string, name: string, harness: string, model: string) => ({ id, name, harness, model, effort: "high" });
  held.view.config = {};
  const names = async () => {
    const view = await open(
      <>
        <SessionHeader session={ID} />
        <SessionConfig session={ID} />
      </>,
    );
    const [harness, title] = [screen.getByTestId("hosted-session-harness"), screen.getByTestId("hosted-session-agent")];
    const said = [harness.textContent, harness.title, title.textContent];
    view.unmount();
    return said;
  };
  daemon.on("GET /settings", { default_harness: { effective: "codex" }, harness_descriptors: null });
  held.view.project = null;
  expect(await names()).toEqual(["codex", "Harness (inherited)", "CInheritcodex · — · —"]);
  held.view.config = { model: "gpt-5.5" };
  expect(await names()).toEqual(["codex", "Harness (inherited)", "CCustomcodex · gpt-5.5 · —"]);
  held.view.config = {};
  expect(daemon.asked(/projects/)).toEqual([]);
  held.view.project = "p1";
  expect(await names()).toEqual(["codex", "Harness (inherited)", "CInheritcodex · — · —"]);
  daemon.on("GET /settings/agent-profiles", { profiles: [profile("cheap", "cheap", "claude", "claude-haiku-5-5"), profile("pro", "all_purpose", "opencode", "claude-sonnet-5-5")] });
  daemon.on("GET /actors/me/agent-default", { profile_id: "cheap" });
  expect(await names()).toEqual(["claude", "Harness (inherited)", expect.stringMatching(/^Inherit.*cheap \(your default\)/)]);
  daemon.on("GET /projects", [{ id: "p0", name: "Other" }, { id: "p1", name: "Shop", agent_choice: { mode: "profile", profile_id: "pro" } }]);
  const whole = await names();
  expect(whole).toEqual(["opencode", "Harness (inherited)", expect.stringMatching(/^Inherit.*all_purpose \(project\)/)]);
  // The same whichever of the four answers comes last.
  const last: Record<string, unknown> = {
    "GET /projects": [{ id: "p1", name: "Shop", agent_choice: { mode: "profile", profile_id: "pro" } }],
    "GET /settings/agent-profiles": { profiles: [profile("pro", "all_purpose", "opencode", "claude-sonnet-5-5")] },
  };
  for (const [route, value] of Object.entries(last)) {
    const slow = later(value);
    daemon.on(route, slow.answer);
    setTimeout(slow.release, 30);
    expect([route, ...(await names())]).toEqual([route, ...whole]);
    daemon.on(route, value);
  }
  daemon.on("GET /projects", [{ id: "p1", name: "Shop" }]);
  const mine = await names();
  const slow = later({ profile_id: "pro" });
  daemon.on("GET /actors/me/agent-default", slow.answer);
  setTimeout(slow.release, 30);
  expect([mine, await names()]).toEqual([
    ["codex", "Harness (inherited)", "CInheritcodex · — · —"],
    ["opencode", "Harness (inherited)", "Inheritall_purpose (your default)"],
  ]);
  // A Project may choose the harness alone.
  daemon.on("GET /actors/me/agent-default", { profile_id: null });
  daemon.on("GET /projects", [{ id: "p1", name: "Shop", harness: "opencode" }]);
  expect(await names()).toEqual(["opencode", "Harness (inherited)", "Inheritopencode · — · —"]);
});

it("the tabs: Details, the journal newest first, then the extensions' own, each handed the session", async () => {
  daemon.on("GET /ext", [
    {
      id: "second",
      name: "Extension second",
      version: "1.0.0",
      ui: {
        bundle_url: "/ext/second/ui.js",
        react_major: hostReactMajor(),
        ui_module_major: null,
        contributions: [{ location: "session/detail", id: "tab", label: "Second", type: "tab", component: "SessionTab" }],
        commands: [],
        locations: [],
      },
    },
  ]);
  setBundleLoader(async () => ({
    SessionTab: ({ entity, context }: TabProps) => {
      const { location, session } = context as SessionTabContext;
      const [first] = useState(entity.id);
      return <p>{`${location}: ${entity.kind} ${first} ${entity.name}, ${JSON.stringify(session)}`}</p>;
    },
  }));
  held.events.push(
    { at: ago(5), kind: "awaiting_user", message: "Which DB?" },
    { at: ago(4), kind: "configured", by: bob },
  );
  const { change } = await open(<SessionTabs session={ID} details={<p>composed by the host</p>} />);
  expect(screen.getByRole("tablist", { name: "Session details" })).toBeInTheDocument();
  const tab = async (name: RegExp) => (fireEvent.click(screen.getByRole("tab", { name })), settled());
  expect(look()).toEqual(["[on Details] [Events 4] [Second]", "composed by the host"]);
  await tab(/Events/);
  expect(look()).toEqual([
    "[Details] [on Events 4] [Second]",
    "Configuration changed bob (test) 4 min ago",
    "Waiting for you 5 min ago “Which DB?”",
    "Running 2 h ago",
    "Opened alice (test) 2 h ago",
  ]);
  await tab(/Second/);
  const handed = (state: string) => `session/detail: session ${ID} demo-agent, ${JSON.stringify({ id: ID, extension: "test", key: "demo-agent", kind: "agent", state })}`;
  expect(look()).toEqual(["[Details] [Events 4] [on Second]", handed("running")]);
  await changed({ state: "ended" }, { at: ago(0), kind: "resumed" }, { at: ago(0), kind: "terminated" }, { at: ago(0), kind: "relaunched" });
  expect(look()).toEqual(["[Details] [Events 7] [on Second]", handed("ended")]);
  await tab(/Events/);
  expect(look().slice(1, 4)).toEqual(["Relaunched just now", "Terminated just now", "Answered just now"]);
  await tab(/Second/);
  // Another session under the same tab: the extension's tab starts anew.
  daemon.on("GET /sessions/twin/hosted", { ...held.view, id: "twin" });
  for (const route of ["events", "live"]) daemon.on(`GET /sessions/twin/${route}`, []);
  const details = <p>composed by the host</p>;
  await change(<SessionTabs session="twin" details={details} />);
  expect(look()).toEqual(["[Details] [Events 0] [on Second]", handed("ended").replaceAll(ID, "twin")]);
  await change(<SessionTabs session={ID} details={details} />);
  // Not readable: no session to hand to an extension.
  await daemon.emit({ type: "hosted_session_forgotten", session: { id: ID, extension: "test" } });
  expect(look()).toEqual(["[on Details] [Events 7]", "composed by the host"]);
  for (const [route, answer] of [["hosted", new Status(404)], ["events", []], ["live", []]] as const) daemon.on(`GET /sessions/none/${route}`, answer);
  await change(<SessionTabs session="none" />);
  await tab(/Events/);
  expect(look()).toEqual(["[Details] [on Events 0]", "<history> No event yet"]);
});

it("the session's terminal and its zoom: the same for every watcher, times the host's (CORE-124)", async () => {
  const terms = layTerminalsOut();
  const onSpectatingChange = vi.fn();
  const both = (host?: number) => (
    <>
      <SessionTerminal session={ID} zoom={host} onSpectatingChange={onSpectatingChange} />
      <TerminalZoom session={ID} />
      <Toaster />
    </>
  );
  const { change, unmount } = await open(both());
  const grid = () => gridOf(terms.last);
  const zoom = () => {
    const root = screen.getByTestId("terminal-zoom");
    const steps = within(root).getAllByRole("radio");
    return [
      steps.map((s) => (s.getAttribute("aria-checked") === "true" ? `(${s.textContent})` : s.textContent)).join(" "),
      ...["Zoom out", "Zoom in"].filter((name) => (button(name) as HTMLButtonElement).disabled).map((name) => `no ${name}`),
      ...((steps[0] as HTMLButtonElement).disabled ? ["off"] : []),
      root.title,
    ].filter(Boolean);
  };
  const pick = async (label: string) => (fireEvent.click(screen.getByRole("radio", { name: label })), settled());
  expect([zoom(), grid()]).toEqual([["50% 75% 100% (125%) 150% 200%"], "64x19 at 16.5px"]);

  await pick("125%");
  await pick("150%");
  expect([zoom(), grid()]).toEqual([["50% 75% 100% 125% (150%) 200%"], "53x16 at 19.8px"]);
  await press("Zoom in");
  await press("Zoom out");
  await press("Zoom out");
  expect(daemon.asked(/PUT/).map((line) => line.split(" ").pop())).toEqual(['{"zoom":150}', '{"zoom":200}', '{"zoom":150}', '{"zoom":125}']);
  // Clicked faster than the daemon answers: the last click wins.
  for (const label of ["100%", "75%", "100%"]) fireEvent.click(screen.getByRole("radio", { name: label }));
  await settled();
  expect(zoom()).toEqual(["50% 75% (100%) 125% 150% 200%"]);
  // Set by another watcher, or between two steps by the host; another session's is not this one's.
  await changed({ terminal_zoom: 50 });
  await daemon.emit({ type: "hosted_session_changed", session: { ...held.view, id: "pdo-hosted-other", terminal_zoom: 200 } });
  expect([zoom(), grid()]).toEqual([["(50%) 75% 100% 125% 150% 200%", "no Zoom out"], "160x48 at 6.6px"]);
  held.view.terminal_zoom = 110;
  await daemon.emit({ type: "resync" });
  await settled();
  expect(zoom()).toEqual(["50% 75% 100% (110%) 125% 150% 200%"]);
  await changed({ terminal_zoom: 100 });
  await change(both(2));
  expect(grid()).toBe("40x12 at 26.4px");
  await change(both(0));
  expect(grid()).toBe("80x24 at 13.2px");

  // Shown at once while it is sent; refused, it goes back and says why.
  const slow = later(refused("Only its owner zooms it."));
  daemon.on(`PUT /sessions/${ID}/terminal-zoom`, slow.answer);
  await pick("200%");
  expect(zoom()).toEqual(["50% 75% 100% 125% 150% (200%)", "no Zoom in"]);
  slow.release();
  await settled();
  expect(zoom()).toEqual(["50% 75% (100%) 125% 150% 200%"]);
  expect(look().at(-1)).toBe("<circle-alert> Terminal zoom: Only its owner zooms it. [<x> Dismiss]");

  // Relaunched, ended before the page or after: a new terminal, once its process is up.
  const states = async (...states: HostedSession["state"][]) => {
    for (const state of states) await changed({ state });
    return terms.all.length;
  };
  await daemon.emit({ type: "hosted_session_changed", session: { ...held.view, id: "pdo-hosted-other", state: "ended" } });
  expect([await states("awaiting_user", "running"), await states("ended"), await states("starting"), await states("running")]).toEqual([1, 1, 1, 2]);
  expect([await states("awaiting_user", "running"), await states("starting", "running"), await states("ended", "running")]).toEqual([2, 3, 4]);
  // A spectator's zoomed font is its largest; a grid that does not fit in it takes a smaller one.
  await changed({ terminal_zoom: 200 });
  const watch = async (cols: number, rows: number) => {
    daemon.socket(`/sessions/${ID}/pty`).say({ type: "role", role: "spectator", pilot: { cols, rows } });
    await settle(20);
    return grid();
  };
  expect([await watch(80, 24), await watch(20, 5)]).toEqual(["80x24 at 13px", "20x5 at 26.4px"]);
  expect(onSpectatingChange.mock.calls.flat().at(-1)).toBe(true);
  unmount();
});

it.each([
  ["a session that carries no zoom", { zoom: 100, hosted: false }, ["‹Only a hosted session has a terminal zoom›"]],
  ["a session this person may not read", refused("Not yours."), ["‹Only a hosted session has a terminal zoom›"]],
  ["a daemon that does not answer", new Status(500), []],
])("the zoom is off for %s, until the stream says otherwise", async (_name, answer, why) => {
  function Hook() {
    const { zoom, hosted } = useTerminalZoom(ID);
    return <p>{`${zoom} % ${hosted}`}</p>;
  }
  const ui = (
    <>
      <TerminalZoom session={ID} />
      <Hook />
    </>
  );
  daemon.on(`GET /sessions/${ID}/terminal-zoom`, answer);
  await open(ui);
  expect(look(true)).toEqual([
    "Terminal zoom same for everyone watching",
    "[off <minus> Zoom out]",
    "[off 50%]‹50%› [off 75%]‹75%› [off on 100%]‹100%› [off 125%]‹125%› [off 150%]‹150%› [off 200%]‹200%›",
    "[off <plus> Zoom in]",
    ...why,
    `100 % ${why.length ? "false" : "null"}`,
  ]);
  daemon.on(`GET /sessions/${ID}/terminal-zoom`, { zoom: 125, hosted: true });
  await daemon.emit({ type: "resync" });
  await settled();
  expect(look().slice(1)).toEqual(["[<minus> Zoom out]", "[50%] [75%] [100%] [on 125%] [150%] [200%]", "[<plus> Zoom in]", "125 % true"]);
});

it("the zoom follows the session shown: a late answer about the one before changes nothing", async () => {
  const slow = later({ zoom: 50, hosted: true });
  daemon.on(`GET /sessions/${ID}/terminal-zoom`, slow.answer);
  daemon.on("GET /sessions/next/terminal-zoom", { zoom: 150, hosted: true });
  daemon.on("PUT /sessions/next/terminal-zoom", { zoom: 200, hosted: true });
  const picked = () => screen.queryAllByRole("radio", { checked: true }).map((step) => step.textContent);
  const { change } = await open(<TerminalZoom session={ID} />);
  expect(screen.getByRole("radiogroup", { name: "Terminal zoom" })).toBeInTheDocument();
  await change(<TerminalZoom session="next" />);
  expect(picked()).toEqual(["150%"]);
  slow.release();
  await settled();
  expect(picked()).toEqual(["150%"]);
  await press("Zoom in");
  expect([picked(), daemon.asked(/PUT/)]).toEqual([["200%"], ['PUT /sessions/next/terminal-zoom {"zoom":200}']]);
});
