import { render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Actor } from "../shared/generated/Actor";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import { useActorsStore } from "../shared/actors/store";
import { registerPageHost } from "../shared/extensions/deepLink";
import { type Asked, later, settle, Status } from "../test/daemon";
import { settled } from "../test/hands";
import { aroundEachPart, daemon } from "../test/parts";
import { createTabCoordinator, type TabCoordinator, type TabMessage } from "./model/tabCoordinator";
import type { WsMessage } from "./model/liveStream";
import { resetSoundAdapter } from "./store/soundAdapter";
import { broadcastChannelTransport, disposeTabCoordinator, initTabCoordinator, TAB_BUS_STORAGE_KEY } from "./store/tabCoordinatorBrowser";
import { resetWaitMemory, useWaitingAlerts } from "./store/useWaitingAlerts";
import { disposeWaitingAlertSettings, getWaitingAlertSettings, initWaitingAlertSettings } from "./store/waitingAlertSettings";

/**
 * The Alerte d'attente (ADR-0100): a node or a Run starts to wait for a person while no tab of PDO is in view, and
 * the browser says so, once. The browser is in memory: its notifications, its sound, its channel between the tabs.
 */
const me: Actor = { kind: "identified", namespace: "iam", id: "sam" };
const alice: Actor = { kind: "identified", namespace: "iam", id: "alice" };

let shown: { title: string; body?: string; tag?: string; closed: boolean; onclick: (() => void) | null }[];
let permission: NotificationPermission;
let visible: boolean;
/** When the last chime rang. */
let rang: number;
let heard: { freq: number; peak: number; at: number }[];
let context: { state: string; resumed: number };
let channels: { name: string; listeners: Set<(e: MessageEvent) => void> }[];
let others: TabCoordinator[];
let listed: Partial<RunListEntry>[];
let say: (message: WsMessage) => void;
let left: number;

/** The oscillators started, with the height each reaches. */
class Sound {
  state = context.state;
  currentTime = 0;
  destination = {};
  node = () => ({ connect: () => {}, disconnect: () => {}, gain: {}, frequency: {} });
  createDynamicsCompressor = this.node;
  createBiquadFilter = this.node;
  resume = async () => void (context.resumed += 1);
  createGain() {
    const env = { peak: 0, connect: () => {}, gain: { value: 0, setValueAtTime: () => {}, exponentialRampToValueAtTime: () => {}, linearRampToValueAtTime: (value: number) => void (env.peak = value) } };
    return env;
  }
  createOscillator() {
    const osc = {
      env: { peak: 0 },
      frequency: { value: 0 },
      connect: (env: { peak: number }) => void (osc.env = env),
      start: (at: number) => void ((rang = Date.now()), heard.push({ freq: Math.round(osc.frequency.value), peak: Number(osc.env.peak.toFixed(2)), at: Number(at.toFixed(2)) })),
      stop: () => {},
    };
    return osc;
  }
}

aroundEachPart({ "GET /runs/*": ({ path }: Asked) => ({ run_id: path.split("/")[2], node_defs: [{ id: "ask", name: "implement" }] }) });
beforeEach(() => {
  [shown, permission, visible, heard, channels, others, left] = [[], "granted", false, [], [], [], 0];
  context = { state: "running", resumed: 0 };
  listed = [{ run_id: "r1", name: "fix-login", created_by: me }];
  class Browser {
    static get permission() {
      return permission;
    }
    closed = false;
    onclick = null;
    constructor(title: string, { body, tag }: NotificationOptions) {
      shown.push(Object.assign(this, { title, body, tag }));
    }
    close() {
      this.closed = true;
    }
  }
  class Channel {
    listeners = new Set<(e: MessageEvent) => void>();
    name: string;
    constructor(name: string) {
      this.name = name;
      channels.push(this);
    }
    postMessage(data: unknown) {
      for (const other of channels) if (other !== this && other.name === this.name) for (const listener of [...other.listeners]) listener({ data } as MessageEvent);
    }
    addEventListener = (_: string, listener: (e: MessageEvent) => void) => void this.listeners.add(listener);
    removeEventListener = (_: string, listener: (e: MessageEvent) => void) => void this.listeners.delete(listener);
    close = () => void channels.splice(channels.indexOf(this), 1);
  }
  vi.stubGlobal("Notification", Browser);
  vi.stubGlobal("BroadcastChannel", Channel);
  vi.stubGlobal("AudioContext", Sound);
  vi.stubGlobal("isSecureContext", true);
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() => (visible ? "visible" : "hidden"));
  vi.spyOn(window, "focus").mockImplementation(() => {});
  useActorsStore.setState({ current: { actor: me } as never });
});
afterEach(() => {
  for (const tab of others) tab.dispose();
  disposeTabCoordinator();
  disposeWaitingAlertSettings();
  resetWaitMemory();
  resetSoundAdapter();
  useActorsStore.setState(useActorsStore.getInitialState(), true);
  window.location.hash = "";
});

function Alerts() {
  useWaitingAlerts({ subscribe: (listener) => ((say = listener), () => {}), runs: listed as RunListEntry[], leaveSurfaces: (then) => ((left += 1), then()) });
  return null;
}
/** The tab opens, with these switches kept by the browser. */
function open(prefs: object = { notification: true, sound: true }) {
  localStorage.setItem("pdo.ui.waitingAlerts", JSON.stringify(prefs));
  initTabCoordinator();
  initWaitingAlertSettings();
  render(<Alerts />);
}
/** Another tab of PDO in the same browser. */
function tab(tabId: string, { inView = false, rings = true } = {}) {
  const at = { inView };
  const coordinator = createTabCoordinator({ transport: broadcastChannelTransport()!, tabId, isVisible: () => at.inView, canPlaySound: () => rings });
  others.push(coordinator);
  return Object.assign(coordinator, { look: (inView: boolean) => ((at.inView = inView), coordinator.announce()) });
}
let id = 0;
const event = (kind: string, payload: object | null = null, over: object = {}): WsMessage =>
  ({ type: "event", event: { id: (id += 1), run_id: "r1", ts: "2026-12-01T10:00:00Z", kind, node_id: "ask", iter: 2, payload, ...over } }) as WsMessage;
const question = (message = "Which storage?", over = {}) => event("node_awaiting_user", { cause: "declared", message }, over);
/** What a message brings: the notifications, then the notes heard. */
async function brings(message: WsMessage, wait = 600) {
  const [before, notes] = [shown.length, heard.length];
  say(message);
  await settled();
  await settle(wait);
  return [...shown.slice(before).map(({ title, body, tag }) => [title, body, tag].join(" | ")), ...heard.slice(notes).map(({ freq }) => freq)];
}

it("says which node waits and why, with the chime of the reason; never what is no wait for a person", async () => {
  open();
  const run = { node_id: null, iter: null };
  const messages: Record<string, WsMessage> = {
    "a question": question(),
    "a wait without a question": event("node_awaiting_user", { cause: "declared", message: "  " }),
    "no cause": event("node_awaiting_user"),
    "a dialog of the harness (CORE-400)": event("node_awaiting_user", { cause: "harness_dialog", message: "Trust this folder?" }),
    "the end of a turn": event("node_awaiting_user", { cause: "turn_ended" }),
    "a completion to approve": event("node_awaiting_user", { cause: "completion_not_released" }),
    "a node parked": event("node_interrupted", { reason: "session_died: the session crashed" }),
    "a node parked, a reason without code": event("node_interrupted", { reason: "the merge failed" }),
    "the Run parked": event("run_interrupted", { reason_code: "run_stalled", reason: "run_stalled: nothing moves" }, run),
    "the Run parked, no reason": event("run_interrupted", null, run),
    "a node without iteration": question("Why?", { iter: null }),
    "a node of no name": question("Why?", { node_id: "lost" }),
    "children at work": event("node_awaiting_user", { reason: "children_pending" }),
    "a child that waits": event("node_awaiting_user", { cause: "child_awaiting" }),
    "a wait of no node": question("Why?", { node_id: null }),
    "a node parked, unnamed": event("node_interrupted", { reason: "x" }, { node_id: null }),
    "a budget reached": event("run_interrupted", { reason_code: "region_budget_exhausted", reason: "budget" }, run),
    "a budget reached, its code in the reason": event("run_interrupted", { reason: "region_budget_exhausted: 3 laps" }, run),
    "no Run": question("Why?", { run_id: "" }),
    "a node that starts": event("node_started"),
    "a resync": { type: "resync" } as WsMessage,
  };
  const said: Record<string, unknown> = {};
  for (const [name, message] of Object.entries(messages)) {
    resetWaitMemory();
    said[name] = await brings(message, 11_000);
  }
  expect(said).toEqual({
    "a question": ["implement is waiting for you | fix-login · Question · « Which storage? » | r1:ask:2", 659, 1319, 1984, 880, 1760, 2649],
    "a wait without a question": ["implement is waiting for you | fix-login · Waiting for your answer | r1:ask:2", 659, 1319, 1984, 880, 1760, 2649],
    "no cause": ["implement is waiting for you | fix-login · Waiting for your answer | r1:ask:2", 659, 1319, 1984, 880, 1760, 2649],
    "a dialog of the harness (CORE-400)": ["implement is waiting for you | fix-login · Question · « Trust this folder? » | r1:ask:2", 659, 1319, 1984, 880, 1760, 2649],
    "the end of a turn": ["implement is waiting for you | fix-login · The agent finished its turn | r1:ask:2", 659, 1319, 1984, 880, 1760, 2649],
    "a completion to approve": ["implement is done, waiting for your go | fix-login · Approve to complete it | r1:ask:2", 523, 1047],
    "a node parked": ["Run paused on an incident | fix-login · implement · the session crashed | r1:ask:2", 262, 523, 788, 220, 440, 662],
    "a node parked, a reason without code": ["Run paused on an incident | fix-login · implement · the merge failed | r1:ask:2", 262, 523, 788, 220, 440, 662],
    "the Run parked": ["Run paused on an incident | fix-login · nothing moves | r1", 262, 523, 788, 220, 440, 662],
    "the Run parked, no reason": ["Run paused on an incident | fix-login | r1", 262, 523, 788, 220, 440, 662],
    "a node without iteration": ["implement is waiting for you | fix-login · Question · « Why? » | r1:ask:1", 659, 1319, 1984, 880, 1760, 2649],
    "a node of no name": ["lost is waiting for you | fix-login · Question · « Why? » | r1:lost:2", 659, 1319, 1984, 880, 1760, 2649],
    "children at work": [],
    "a child that waits": [],
    "a wait of no node": [],
    "a node parked, unnamed": [],
    "a budget reached": [],
    "a budget reached, its code in the reason": [],
    "no Run": [],
    "a node that starts": [],
    "a resync": [],
  });
});

it("alerts by the switches of this browser and what it allows; nothing at all by default", async () => {
  const both = { notification: true, sound: true };
  const cases: [string, object, () => void][] = [
    ["the defaults", {}, () => {}],
    ["the notification alone", { notification: true }, () => {}],
    ["the sound alone", { sound: true }, () => {}],
    ["not asked yet", both, () => (permission = "default")],
    ["refused", both, () => (permission = "denied")],
    ["not a secure page", both, () => vi.stubGlobal("isSecureContext", false)],
    ["no notification in this browser", both, () => vi.stubGlobal("Notification", undefined)],
    ["no sound in this browser", both, () => vi.stubGlobal("AudioContext", undefined)],
    ["a tab never clicked", both, () => vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { userActivation: { hasBeenActive: false } }))],
    ["a sound the browser holds", both, () => (context.state = "suspended")],
    ["values of another version", { notification: "yes", sound: 1, scope: "everyone" }, () => {}],
  ];
  const said: Record<string, unknown> = {};
  for (const [name, prefs, given] of cases) {
    const [, secure, notification, audio, nav] = [permission, isSecureContext, Notification, AudioContext, navigator];
    given();
    resetWaitMemory();
    resetSoundAdapter();
    open(prefs);
    said[name] = (await brings(question())).map((line) => String(line).split(" | ")[0]);
    [permission, context.state] = ["granted", "running"];
    for (const [key, value] of Object.entries({ isSecureContext: secure, Notification: notification, AudioContext: audio, navigator: nav })) vi.stubGlobal(key, value);
  }
  expect(said).toEqual({
    "the defaults": [],
    "the notification alone": ["implement is waiting for you"],
    "the sound alone": ["659", "1319", "1984", "880", "1760", "2649"],
    "not asked yet": ["659", "1319", "1984", "880", "1760", "2649"],
    "refused": ["659", "1319", "1984", "880", "1760", "2649"],
    "not a secure page": ["659", "1319", "1984", "880", "1760", "2649"],
    "no notification in this browser": ["659", "1319", "1984", "880", "1760", "2649"],
    "no sound in this browser": ["implement is waiting for you"],
    "a tab never clicked": ["implement is waiting for you"],
    "a sound the browser holds": ["implement is waiting for you", "659", "1319", "1984", "880", "1760", "2649"],
    "values of another version": [],
  });
  expect(context.resumed).toBe(1);
  // Refused later: the switch falls, for good; what another tab turns on counts here at once.
  const kept = () => (JSON.parse(localStorage.getItem("pdo.ui.waitingAlerts")!) as { notification: boolean }).notification;
  open({ notification: true });
  const states = [kept()];
  for (const now of ["denied", "granted"] as const) {
    permission = now;
    window.dispatchEvent(new Event("focus"));
    states.push(kept());
  }
  expect(states).toEqual([true, false, false]);
  localStorage.setItem("pdo.ui.waitingAlerts", '{"notification":true}');
  window.dispatchEvent(new StorageEvent("storage", { key: "pdo.ui.waitingAlerts" }));
  expect(kept()).toBe(true);
  resetWaitMemory();
  expect(await brings(question())).toHaveLength(1);
  // One Projet checked in place of another, in another tab: this one follows.
  const chosen = ["p1", "p2"].map((id) => {
    localStorage.setItem("pdo.ui.waitingAlerts", JSON.stringify({ notification: true, scope: "projects", projects: [id] }));
    window.dispatchEvent(new StorageEvent("storage", { key: "pdo.ui.waitingAlerts" }));
    return getWaitingAlertSettings().prefs.projects;
  });
  expect(chosen).toEqual([["p1"], ["p2"]]);
});

it("a notification refused in the browser's own settings turns the switch off at once, where the browser says so", async () => {
  const status = new EventTarget();
  const answer = later(status);
  vi.stubGlobal("navigator", { permissions: { query: ({ name }: { name: string }) => (name === "notifications" ? answer.answer() : null) } });
  open({ notification: true });
  answer.release();
  await settled();
  const kept = () => (JSON.parse(localStorage.getItem("pdo.ui.waitingAlerts")!) as { notification: boolean }).notification;
  const change = (now: NotificationPermission) => ((permission = now), status.dispatchEvent(new Event("change")), kept());
  expect([kept(), change("granted"), change("denied")]).toEqual([true, true, false]);
  // Nothing is listened to any more once the app lets go, even when the browser answers after.
  const late = later(status);
  const follows = vi.spyOn(status, "addEventListener");
  vi.stubGlobal("navigator", { permissions: { query: late.answer } });
  permission = "granted";
  open({ notification: true });
  disposeWaitingAlertSettings();
  late.release();
  await settled();
  expect(follows).not.toHaveBeenCalled();
});

it("rings the notes of the chime, once every ten seconds whatever the number of alerts", async () => {
  open({ sound: true, scope: "all" });
  await brings(question());
  expect(heard).toEqual([
    { freq: 659, peak: 0.6, at: 0.01 },
    { freq: 1319, peak: 0.15, at: 0.01 },
    { freq: 1984, peak: 0.05, at: 0.01 },
    { freq: 880, peak: 0.6, at: 0.17 },
    { freq: 1760, peak: 0.15, at: 0.17 },
    { freq: 2649, peak: 0.05, at: 0.17 },
  ]);
  const after = (ms: number) => settle(rang + ms - Date.now());
  await after(10_000);
  expect(await brings(event("node_interrupted", null, { node_id: "a" }))).toHaveLength(6);
  await after(9_999);
  expect(await brings(event("node_interrupted", null, { node_id: "b" }))).toEqual([]);
});

it("alerts for the Runs of the scope chosen: launched by me, its root when an agent created it, or by Projet", async () => {
  const agent: Actor = { kind: "agent", run_id: "root", node_id: "n" } as Actor;
  daemon.on("GET /runs/*", ({ path }: Asked) => asked[path.split("/")[2]] ?? new Status(404));
  let asked: Record<string, object> = {};
  const child = { run_id: "r1", parent_run_id: "root", created_by: agent };
  const cases: [string, object, Partial<RunListEntry>[], Record<string, object>?][] = [
    ["mine", {}, [{ run_id: "r1", created_by: me }]],
    ["another's", {}, [{ run_id: "r1", created_by: alice }]],
    ["nobody's (an old Run)", {}, [{ run_id: "r1" }]],
    ["a child of mine", {}, [{ ...child, root_run_id: "root" }, { run_id: "root", created_by: me }]],
    ["a child of another's", {}, [{ ...child, root_run_id: "root" }, { run_id: "root", created_by: alice }]],
    ["a grandchild, its root not said", {}, [{ ...child, parent_run_id: "mid" }, { run_id: "mid", parent_run_id: "root", created_by: agent }], { root: { run_id: "root", created_by: me } }],
    ["a child whose root is unreadable: judged on itself", {}, [{ ...child, root_run_id: "root" }]],
    ["a child of mine whose root is unreadable", {}, [{ ...child, root_run_id: "root", created_by: me }]],
    ["a loop of parents", {}, [{ ...child, created_by: me }, { run_id: "root", parent_run_id: "r1", created_by: alice }]],
    ["not listed yet", {}, [], { r1: { run_id: "r1", name: "fresh", created_by: me, node_defs: [{ id: "ask", name: "build" }] } }],
    ["not readable", {}, []],
    ["in a Projet checked", { scope: "projects", projects: ["p1", 3, ""] }, [{ run_id: "r1", created_by: alice, project_id: "p1" }]],
    ["in another Projet", { scope: "projects", projects: ["p1"] }, [{ run_id: "r1", created_by: me, project_id: "p2" }]],
    ["in no Projet", { scope: "projects", projects: ["p1"] }, [{ run_id: "r1", created_by: me }]],
    ["no Projet checked", { scope: "projects" }, [{ run_id: "r1", created_by: me, project_id: "p1" }]],
    ["all, whoever launched it", { scope: "all" }, [{ run_id: "r1", created_by: alice, name: " ", pipeline_name: "nightly" }]],
    ["all, not readable", { scope: "all" }, []],
  ];
  const said: Record<string, unknown> = {};
  for (const [name, prefs, runs, answers = {}] of cases) {
    [listed, asked] = [runs, answers];
    resetWaitMemory();
    open({ notification: true, ...prefs });
    const before = daemon.asked(/./).length;
    said[name] = [(await brings(question())).join(), daemon.asked(/./).slice(before).join()];
  }
  expect(said).toEqual({
    "mine": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
    "another's": ["", ""],
    "nobody's (an old Run)": ["", ""],
    "a child of mine": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
    "a child of another's": ["", ""],
    "a grandchild, its root not said": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/root,GET /runs/r1"],
    "a child whose root is unreadable: judged on itself": ["", "GET /runs/root,GET /runs/root"],
    "a child of mine whose root is unreadable": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/root,GET /runs/root,GET /runs/r1"],
    "a loop of parents": ["", ""],
    "not listed yet": ["build is waiting for you | fresh · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
    "not readable": ["", "GET /runs/r1"],
    "in a Projet checked": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
    "in another Projet": ["", ""],
    "in no Projet": ["", ""],
    "no Projet checked": ["", ""],
    "all, whoever launched it": ["ask is waiting for you | nightly · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
    "all, not readable": ["ask is waiting for you | r1 · Question · « Which storage? » | r1:ask:2", "GET /runs/r1"],
  });
  useActorsStore.setState({ current: null });
  listed = [{ run_id: "r1", created_by: me }];
  resetWaitMemory();
  open({ notification: true });
  expect(await brings(question())).toEqual([]);
  // Without accounts, whoever is at this machine is one person.
  const local: Actor = { kind: "local_operator" };
  useActorsStore.setState({ current: { actor: local } as never });
  listed = [{ run_id: "r1", created_by: { ...local } }];
  resetWaitMemory();
  open({ notification: true });
  expect(await brings(question())).toHaveLength(1);
});

it("alerts once per wait: a question changed is the same wait, until it is lifted or the stream was cut", async () => {
  open({ notification: true });
  const alerts = async (message: WsMessage) => (await brings(message)).length;
  expect([await alerts(question()), await alerts(question("Or SQLite?")), await alerts(question("Why?", { iter: 3 })), await alerts(question("Why?", { node_id: "other" }))]).toEqual([1, 0, 1, 1]);
  const lifted: Record<string, number> = {};
  for (const kind of ["node_resumed", "node_completion_released", "node_completed", "node_failed", "node_stopped", "node_started", "node_auto_completed", "node_invalidated", "node_output"]) {
    await alerts(event(kind));
    lifted[kind] = await alerts(question());
  }
  expect(lifted).toEqual({
    "node_resumed": 1,
    "node_completion_released": 1,
    "node_completed": 1,
    "node_failed": 1,
    "node_stopped": 1,
    "node_started": 1,
    "node_auto_completed": 1,
    "node_invalidated": 1,
    "node_output": 0,
  });
  // Lifted: every iteration of that node, not the other node; a resync forgets them all.
  await alerts(event("node_resumed", { source: "agent_resumed" }));
  expect([await alerts(question("Why?", { iter: 3 })), await alerts(question("Why?", { node_id: "other" }))]).toEqual([1, 0]);
  await alerts({ type: "resync" } as WsMessage);
  expect(await alerts(question("Why?", { node_id: "other" }))).toBe(1);
  const pending = event("node_awaiting_user", { reason: "children_pending" });
  expect([await alerts(event("node_resumed")), await alerts(pending), await alerts(question())]).toEqual([0, 0, 1]);
});

it("opens the Run on its node from the notification, in front, once what covers it is closed", async () => {
  open({ notification: true });
  const unregister = registerPageHost();
  await brings(question());
  expect([left, window.location.hash]).toEqual([0, ""]);
  shown[0].onclick!();
  expect([shown[0].closed, vi.mocked(window.focus).mock.calls.length, left, window.location.hash]).toEqual([true, 1, 1, "#/runs/r1/nodes/ask"]);
  await brings(event("run_interrupted", null, { node_id: null, iter: null }));
  shown[1].onclick!();
  expect(window.location.hash).toBe("#/runs/r1");
  unregister();
});

it("stays silent while any tab of PDO is in view, this one or another, for as long as that one is alive", async () => {
  open({ notification: true });
  const alerts = async () => (resetWaitMemory(), (await brings(question())).length);
  visible = true;
  expect(await alerts()).toBe(0);
  visible = false;
  const other = tab("other", { inView: true });
  const said: Record<string, number> = { "another tab in view": await alerts() };
  other.look(false);
  said["the other hidden"] = await alerts();
  other.look(true);
  said["the other back in view"] = await alerts();
  await settle(14_000);
  said["no news for 15 s"] = await alerts();
  await settle(1_000);
  said["no news for more"] = await alerts();
  other.look(true);
  other.dispose();
  said["the other closed"] = await alerts();
  expect(said).toEqual({ "another tab in view": 0, "the other hidden": 1, "the other back in view": 0, "no news for 15 s": 0, "no news for more": 1, "the other closed": 1 });
  // This tab says where it stands to a tab that opens, when it changes, every five seconds, and when it goes.
  const told: TabMessage[] = [];
  broadcastChannelTransport()!.subscribe((message) => told.push(message));
  const news = () => told.splice(0).map(({ tabId, ...rest }) => (expect(tabId).not.toBe(""), rest));
  await settle(5_000);
  const beat = news();
  visible = true;
  document.dispatchEvent(new Event("visibilitychange"));
  const change = news();
  tab("late");
  const greeting = news();
  window.dispatchEvent(new Event("pagehide"));
  const bye = news();
  await settle(5_000);
  expect({ beat, change, greeting, bye, after: news() }).toEqual({
    "beat": [{ type: "state", visible: false, soundAt: null }],
    "change": [{ type: "state", visible: true, soundAt: null }],
    "greeting": [{ type: "state", visible: true, soundAt: null }, { type: "hello", visible: false, soundAt: null }],
    "bye": [{ type: "bye" }],
    "after": [],
  });
  window.dispatchEvent(Object.assign(new Event("pageshow"), { persisted: false }));
  expect(news()).toEqual([]);
  window.dispatchEvent(Object.assign(new Event("pageshow"), { persisted: true }));
  expect(news()).toEqual([{ type: "hello", visible: true, soundAt: null }, { type: "state", visible: false, soundAt: null }]);
});

it("lets one tab alone speak: the first to claim, then the smallest name, one that may ring before one that may not", async () => {
  const claim = async (...tabs: [TabCoordinator, number][]) => {
    const key = `k${(id += 1)}`;
    const won: string[] = [];
    for (const [one, wait] of tabs) {
      await settle(wait);
      void one.claim(key).then((mine) => mine && won.push(one.tabId));
    }
    await settle(400);
    return won.join();
  };
  const [a, b, mute] = [tab("a"), tab("b"), tab("0", { rings: false })];
  const first = {
    "one alone": await claim([b, 0]),
    "together": await claim([b, 0], [a, 0]),
    "the first": await claim([b, 0], [a, 100]),
    "after the first has spoken": await claim([b, 0], [a, 300]),
    "one that may not ring": await claim([mute, 0], [b, 50]),
    "nobody else": await claim([mute, 0]),
  };
  expect(first).toEqual({ "one alone": "b", "together": "a", "the first": "b", "after the first has spoken": "b", "one that may not ring": "b", "nobody else": "0" });
  // One that closes before it spoke hands over; one that has spoken does not.
  const [c, d, won] = [tab("c"), tab("d"), [] as string[]];
  void c.claim("x").then((mine) => mine && won.push("c"));
  void d.claim("x").then((mine) => mine && won.push("d"));
  c.dispose();
  await settle(400);
  expect([won.join(), await c.claim("y")]).toEqual(["d", false]);
  void a.claim("z").then((mine) => mine && won.push("a"));
  await settle(300);
  a.dispose();
  void b.claim("z").then((mine) => mine && won.push("b"));
  await settle(400);
  expect(won).toEqual(["d", "a"]);
});

it("shares the alert and the ten seconds of the sound with the other tabs", async () => {
  open();
  const other = tab("0");
  // The other tab saw the same event at the same instant: it speaks, this one stays silent.
  const both = question();
  void other.claim(`r1:ask:2#${both.event!.id}#node_awaiting_user`);
  expect(await brings(both)).toEqual([]);
  // Two tabs that speak of two waits ring once.
  const mine = question("Why?", { iter: 3 });
  say(mine);
  await settle(240);
  void other.claim("sound@none");
  await settle(600);
  expect([shown.length, heard.length]).toEqual([1, 0]);
  other.noteSound(Date.now());
  expect(await brings(question("Why?", { iter: 4 }))).toEqual(["implement is waiting for you | fix-login · Question · « Why? » | r1:ask:4"]);
  await settle(10_000);
  expect(await brings(question("Why?", { iter: 5 }))).toEqual(["implement is waiting for you | fix-login · Question · « Why? » | r1:ask:5", 659, 1319, 1984, 880, 1760, 2649]);
  // Every tab knows of the last chime, one that opens too; an older one changes nothing.
  const late = tab("late");
  other.noteSound(1_000);
  expect([late.lastSoundAt() === other.lastSoundAt(), late.lastSoundAt()! > 1_000]).toEqual([true, true]);
});

it("talks through the storage of the browser where there is no channel", async () => {
  vi.stubGlobal("BroadcastChannel", undefined);
  open({ notification: true });
  const posted = () => (JSON.parse(localStorage.getItem(TAB_BUS_STORAGE_KEY)!) as { message: TabMessage }).message;
  expect(posted()).toMatchObject({ type: "hello", visible: false, soundAt: null });
  const hear = (value: string | null, key = TAB_BUS_STORAGE_KEY) => window.dispatchEvent(new StorageEvent("storage", { key, newValue: value }));
  const state = JSON.stringify({ message: { type: "state", tabId: "y", visible: true, soundAt: null } });
  hear(state, "another.key");
  hear(null);
  hear("not json");
  hear('{"message":{"type":"state"}}');
  expect(await brings(question())).toHaveLength(1);
  hear(state);
  resetWaitMemory();
  expect(await brings(question())).toEqual([]);
  disposeTabCoordinator();
  expect(posted()).toMatchObject({ type: "bye" });
  localStorage.clear();
  hear(state);
  expect(localStorage.getItem(TAB_BUS_STORAGE_KEY)).toBeNull();
});
