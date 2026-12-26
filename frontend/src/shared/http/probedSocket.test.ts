import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle, Status, type FakeDaemon } from "../../test/daemon";
import { backoffDelay, openProbedSocket, type ProbedSocket, type ProbedSocketOptions } from "./probedSocket";
import { resetSignInForTests } from "./signIn";

const SILENCE = 30_000;
const SIGN_IN = new Status(401, { error: "unauthenticated", redirect: "/ext/test/sign-in" });

let daemon: FakeDaemon;
let probe: unknown;
let log: string[];
let started: number;
let opened: ProbedSocket[];
const note = (what: string) => log.push(`${Math.round((Date.now() - started) / 10) / 100} ${what}`);
/** What happened since the last look, each line with its second. */
const since = () => log.splice(0);

beforeEach(() => {
  daemon = fakeDaemon();
  probe = {};
  log = [];
  opened = [];
  started = Date.now();
  const answer = fetch;
  vi.stubGlobal("fetch", (path: string, init: RequestInit) => {
    note(`probe ${path}${init.cache === "no-store" ? "" : ", from the browser's own copy"}`);
    if (probe === "nothing") return Promise.reject(new TypeError("NetworkError"));
    if (probe === "hangs") return new Promise((_, reject) => init.signal!.addEventListener("abort", () => reject(new DOMException("aborted"))));
    daemon.on("GET /actors/me", probe);
    return answer(path, init);
  });
  resetSignInForTests();
  show("visible");
});
afterEach(() => {
  opened.forEach((s) => s.close());
  Reflect.deleteProperty(document, "visibilityState");
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function show(state: DocumentVisibilityState) {
  Object.defineProperty(document, "visibilityState", { configurable: true, value: state });
  document.dispatchEvent(new Event("visibilitychange"));
}
function open(options: ProbedSocketOptions = {}, path = "/ws") {
  const socket = openProbedSocket(path, options);
  opened.push(socket);
  socket.onState(note);
  return socket;
}

it("spaces the probes from a second to thirty, a random half taken off", () => {
  expect([backoffDelay(0, () => 1), backoffDelay(0, () => 0), backoffDelay(1, () => 1), backoffDelay(3, () => 0.5), backoffDelay(20, () => 1), backoffDelay(20, () => 0)]).toEqual([
    1_000, 500, 2_000, 6_000, 30_000, 15_000,
  ]);
});

it("opens the event stream only once the daemon answers, and opens it again after each loss", async () => {
  probe = "nothing";
  const socket = open({ silenceMs: SILENCE });
  const heard: unknown[] = [];
  const stop = socket.onMessage((data) => typeof data === "string" && data.includes("heartbeat") ? null : heard.push(data));
  expect([socket.state, socket.send("too early")]).toEqual(["connexion", false]);
  await settle(50_000);
  expect(since()).toEqual(["0 probe /actors/me", "0 hors_ligne", ...[0.75, 2.25, 5.25, 11.25, 23.25, 45.75].map((s) => `${s} probe /actors/me`)]);

  // Hidden, nothing is asked; back in sight, at once.
  show("hidden");
  await settle(120_000);
  window.dispatchEvent(new Event("online"));
  await settle();
  expect(since()).toEqual([]);
  probe = new Status(500); // a proxy in front of a stopped daemon
  show("visible");
  await settle();
  expect([since(), daemon.sockets]).toEqual([["170 probe /actors/me"], []]);
  probe = "hangs";
  await settle(24_000);
  expect(since()).toEqual(["192.5 probe /actors/me"]);
  probe = {};
  let early: boolean | undefined;
  daemon.refuses = () => ((early = socket.send("while it opens")), false);
  await settle(24_000);
  expect([since(), early]).toEqual([["217 probe /actors/me", "217 ouvert"], false]); // 2 s of hanging, then 22.5 s

  const [first] = daemon.sockets;
  expect([first.path, first.binaryType, socket.send("hello"), first.received]).toEqual(["/ws", "arraybuffer", true, ["hello"]]);
  first.say("text");
  first.print("é");
  stop();
  first.say("nobody listens");
  expect(heard).toEqual(["text", new TextEncoder().encode("é").buffer]);

  // Hidden, an open socket stays open. A beat now and then is enough.
  show("hidden");
  await settle(600_000);
  show("visible");
  expect(since()).toEqual([]);

  // Dropped: the first wait is short again.
  first.end(1006);
  await settle(1_000);
  expect(since()).toEqual(["818 hors_ligne", "818.75 probe /actors/me", "818.75 ouvert"]);
  expect([socket.state, daemon.sockets.length]).toEqual(["ouvert", 2]);

  // Silent for the delay, though the connection never said it closed.
  daemon.mute = true;
  await settle(SILENCE - 5_000);
  expect(since()).toEqual([]);
  await settle(6_000);
  daemon.mute = false;
  const [dead, probed, back] = since().map((line) => line.split(" "));
  expect([dead[1], probed[1], back[1], Number(probed[0]) - Number(dead[0])]).toEqual(["hors_ligne", "probe", "ouvert", 0.75]);
  expect(daemon.sockets.map((s) => s.readyState)).toEqual([3, 3, 1]);
  daemon.sockets[1].end(1006); // its late close changes nothing
  expect(socket.state).toBe("ouvert");

  // The browser goes offline, then comes back.
  probe = "nothing";
  window.dispatchEvent(new Event("offline"));
  expect([socket.state, daemon.sockets[2].readyState]).toEqual(["hors_ligne", 3]);
  await settle(3_000);
  since();
  probe = {};
  window.dispatchEvent(new Event("online"));
  await settle();
  expect(since().map((line) => line.split(" ")[1])).toEqual(["probe", "ouvert"]);

  // A hidden tab's timers are held back: the silence is judged when it shows.
  show("hidden");
  vi.setSystemTime(Date.now() + SILENCE + 1);
  show("visible");
  await settle();
  expect(since().map((line) => line.split(" ")[1])).toEqual(["hors_ligne", "probe", "ouvert"]);

  socket.close();
  socket.close();
  await settle(120_000);
  window.dispatchEvent(new Event("online"));
  expect([socket.state, socket.send("late"), daemon.sockets.at(-1)!.closedWith, daemon.sockets.length, since()]).toEqual(["hors_ligne", false, 1000, 5, []]);
});

it("opens again, or stays down, by how the socket ended and what the caller wants", async () => {
  const ends: Record<string, () => void | Promise<void>> = {
    "dropped (1006)": () => daemon.sockets[0].end(1006),
    "the daemon goes away (1001)": () => daemon.sockets[0].end(1001),
    "closed by the daemon (1005)": () => daemon.sockets[0].end(1005),
    "ended (1000)": () => daemon.sockets[0].end(1000),
    silent: async () => {
      daemon.mute = true;
      await settle(SILENCE + 5_000);
    },
    "refused at its upgrade": () => {},
    "dropped, then refused": async () => {
      daemon.sockets[0].end(1006);
      daemon.refuses = () => true;
      await settle(1_000);
    },
  };
  const after = async (reconnect: ProbedSocketOptions["reconnect"], how: string) => {
    daemon.sockets.length = 0;
    daemon.mute = false;
    daemon.refuses = () => how.startsWith("refused");
    const socket = open({ reconnect, silenceMs: SILENCE }, "/sessions/s1/pty");
    await settle();
    await ends[how]();
    daemon.refuses = () => false;
    await settle(20_000);
    const seen = [since().map((line) => line.split(" ")[1]).join(", "), socket.state, daemon.sockets.length];
    socket.close();
    return seen;
  };
  const seen: Record<string, unknown> = {};
  for (const how of Object.keys(ends)) seen[how] = [await after(true, how), await after("after-drop", how), await after(false, how)];
  const reopened = ["probe, ouvert, hors_ligne, probe, ouvert", "ouvert", 2];
  const down = ["probe, ouvert, hors_ligne", "hors_ligne", 1];
  const asksWhy = ["probe, hors_ligne, probe", "hors_ligne", 1];
  expect(seen).toEqual({
    "dropped (1006)": [reopened, reopened, down],
    "the daemon goes away (1001)": [reopened, reopened, down],
    "closed by the daemon (1005)": [reopened, down, down],
    "ended (1000)": [reopened, down, down],
    silent: [reopened, reopened, down],
    "refused at its upgrade": [["probe, hors_ligne, probe, ouvert", "ouvert", 2], asksWhy, asksWhy],
    "dropped, then refused": [["probe, ouvert, hors_ligne, probe, probe, ouvert", "ouvert", 3], ["probe, ouvert, hors_ligne, probe, hors_ligne, probe", "hors_ligne", 2], down],
  });
});

it("asks why once the upgrade is refused, says the end even when it was down already, and goes to sign in when that is why", async () => {
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, origin: "http://localhost", host: window.location.host, pathname: "/", search: "", hash: "", assign });
  probe = "nothing";
  open({ reconnect: "after-drop" }, "/sessions/s1/pty");
  await settle();
  probe = {};
  daemon.refuses = () => ((probe = SIGN_IN), true); // the session ended between the two
  await settle(1_000);
  expect(assign.mock.calls).toEqual([["/ext/test/sign-in?next=%2F"]]);
  expect(since()).toEqual(["0 probe /actors/me", "0 hors_ligne", "0.75 probe /actors/me", "0.75 hors_ligne", "0.75 probe /actors/me"]);
  await settle(60_000);
  expect([since(), daemon.sockets.length]).toEqual([[], 1]);
});

it("goes to the sign-in page when the session is refused, and opens nothing", async () => {
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, origin: "http://localhost", host: window.location.host, pathname: "/", search: "", hash: "", assign });
  probe = SIGN_IN;
  open();
  await settle(60_000);
  expect([since(), daemon.sockets, assign.mock.calls]).toEqual([["0 probe /actors/me", "0 hors_ligne"], [], [["/ext/test/sign-in?next=%2F"]]]);

  // Refused with no page to go to: it asks again.
  resetSignInForTests();
  probe = new Status(401, { error: "unauthenticated" });
  open();
  await settle(1_000);
  expect([since().length, daemon.sockets, assign.mock.calls.length]).toEqual([3, [], 1]);
});

it("keeps a hidden tab awake only while its caller says so", async () => {
  show("hidden");
  let awake = false;
  open({ whileHidden: () => awake });
  await settle(60_000);
  expect(since()).toEqual([]);
  awake = true;
  open({ whileHidden: () => awake });
  await settle();
  expect(since()).toEqual(["60 probe /actors/me", "60 ouvert"]);
  awake = false;
  daemon.sockets[0].end(1006);
  await settle(60_000);
  expect(since()).toEqual(["60 hors_ligne"]);
});

it("opens nothing once closed, and never drops a silent socket nobody asked to watch", async () => {
  open().close();
  await settle(5_000);
  expect([since(), daemon.sockets]).toEqual([["0 probe /actors/me"], []]);
  daemon.mute = true;
  const socket = open();
  await settle(600_000);
  window.dispatchEvent(new Event("offline"));
  expect([socket.state, daemon.sockets.length]).toEqual(["ouvert", 1]);
});
