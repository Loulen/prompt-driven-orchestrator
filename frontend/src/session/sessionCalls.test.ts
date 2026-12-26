import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { fakeDaemon, settle, Socket, Status, type FakeDaemon } from "../test/daemon";
import * as hosted from "./api/hostedSessions";
import { interruptNode } from "./api/interrupt";
import * as sessions from "./api/sessions";
import * as support from "./api/support";
import { resetPosteForTests } from "./model/poste";
import { useDaemonSessions } from "./store/useDaemonSessions";

let daemon: FakeDaemon;
beforeEach(() => {
  localStorage.setItem("pdo.poste", "me");
  daemon = fakeDaemon();
});
afterEach(() => {
  localStorage.clear();
  resetPosteForTests();
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const CHOICE = { mode: "profile", profile_id: "p" } as const;
/** Each call, the request it sends, what its failure is called, and who says it: a toast, or the caller. */
const CALLS: [() => Promise<unknown>, string, string, "toast" | "caller"][] = [
  [() => sessions.fetchSessions(), "GET /sessions", "GET /sessions", "caller"],
  [() => sessions.attachSession("s/1"), "POST /sessions/s%2F1/attach", "attach", "caller"],
  [() => sessions.fetchPtyAccess("s/1"), "GET /sessions/s%2F1/pty/access", "terminal access", "caller"],
  [() => sessions.attachManager("r/1"), "POST /sessions/r%2F1/manager/attach", "manager attach", "caller"],
  [() => sessions.openRunShell("r/1"), "POST /sessions/r%2F1/shell", "Opening shell", "toast"],
  [() => sessions.fetchPane("r/1", "n/1", 2), "GET /runs/r%2F1/nodes/n%2F1/pane?iter=2", "GET pane", "caller"],
  [() => sessions.sendTextToNodeTerminal("r/1", "n/1", 2, "hi"), 'POST /runs/r%2F1/nodes/n%2F1/terminal-text {"iter":2,"text":"hi","poste":"me"}', "Sending to terminal", "toast"],
  [() => sessions.answerNativeQuestion("r/1", "n/1", { iter: 2 } as never), 'POST /runs/r%2F1/nodes/n%2F1/native-question/answer {"iter":2}', "Answering the question", "toast"],
  [() => sessions.replyToNode("r/1", "n/1", 2, "hi"), 'POST /runs/r%2F1/nodes/n%2F1/reply {"iter":2,"text":"hi","poste":"me"}', "Sending the reply", "toast"],
  [() => sessions.writeAgentInput("r/1", "n/1", 2, "hi"), 'POST /runs/r%2F1/nodes/n%2F1/input {"iter":2,"text":"hi","poste":"me"}', "Writing the draft into the terminal", "caller"],
  [() => sessions.takeAgentInput("r/1", "n/1", 2), 'POST /runs/r%2F1/nodes/n%2F1/input/take {"iter":2,"poste":"me"}', "Reading the terminal's input", "caller"],
  [() => sessions.fetchTerminalZoom("s/1"), "GET /sessions/s%2F1/terminal-zoom", "terminal zoom", "caller"],
  [() => sessions.putTerminalZoom("s/1", 125), 'PUT /sessions/s%2F1/terminal-zoom {"zoom":125}', "Terminal zoom", "caller"],
  [() => hosted.fetchHostedSession("s/1"), "GET /sessions/s%2F1/hosted", "hosted session", "caller"],
  [() => hosted.terminateHostedSession("s/1"), "POST /sessions/s%2F1/terminate", "Terminating session", "toast"],
  [() => hosted.relaunchHostedSession("s/1"), "POST /sessions/s%2F1/relaunch", "Relaunching session", "toast"],
  [() => hosted.configureHostedSession("s/1", { harness: "pi" }), 'PUT /sessions/s%2F1/config {"harness":"pi"}', "Saving session configuration", "toast"],
  [() => hosted.fetchHostedSessionEvents("s/1"), "GET /sessions/s%2F1/events", "session events", "caller"],
  [() => hosted.fetchHostedLiveArtifacts("s/1"), "GET /sessions/s%2F1/live", "live artifacts", "caller"],
  [() => hosted.fetchHostedLiveArtifactText("s/1", "a b/c?.md"), "GET /sessions/s%2F1/live/a%20b/c%3F.md", "a b/c?.md", "caller"],
  [() => support.fetchSupportAgent(), "GET /sessions/support", "support agent", "caller"],
  [() => support.openSupportAgent(CHOICE, " ", false), 'POST /sessions/support {"choice":{"mode":"profile","profile_id":"p"},"replace":false}', "Open support agent", "toast"],
  [() => support.openSupportAgent(CHOICE, " hi ", true), 'POST /sessions/support {"choice":{"mode":"profile","profile_id":"p"},"replace":true,"question":"hi"}', "Open support agent", "toast"],
  [() => support.askSupportAgent("hi"), 'POST /sessions/support/ask {"question":"hi"}', "Ask the support agent", "toast"],
  [() => support.closeSupportAgent(), "DELETE /sessions/support", "End session", "toast"],
  [() => support.keepSupportAgent(), "POST /sessions/support/keep", "Keep", "toast"],
];
const toasts = () => useToasts.getState().toasts.map((t) => `${t.title}: ${t.message}`);

it("the calls send what the daemon expects, and name what failed when it does not answer", async () => {
  const got: unknown[][] = [];
  for (const [call] of CALLS) {
    daemon.down = false;
    await call().catch(() => null);
    const raw = daemon.unknown.pop()!;
    const line = raw + daemon.asked().at(-1)!.slice(decodeURIComponent(raw).length);
    resetToasts();
    daemon.down = true;
    got.push([line, await call().then(() => "no failure", (e: Error) => e.message), toasts()]);
  }
  const lost = `could not reach ${location.host} (Failed to fetch).`;
  expect(got).toEqual(CALLS.map(([, line, name, who]) => [line, `${name} failed: ${lost}`, who === "toast" ? [`${name} failed: ${lost}`] : []]));
});

it("a refused reply is said at the gesture, not in a toast", async () => {
  const said: Record<number, string[]> = {};
  for (const status of [400, 403, 404, 409, 500]) {
    daemon.on("POST /runs/r1/nodes/n1/reply", new Status(status, { error: "no" }));
    await sessions.replyToNode("r1", "n1", 1, "hi").catch(() => null);
    said[status] = toasts();
  }
  expect(said).toEqual({ 400: [], 403: [], 404: [], 409: [], 500: ["Sending the reply failed: no"] });
});

it("a live artifact is served under its own path, or downloaded", () => {
  expect([hosted.hostedLiveArtifactUrl("s/1", "a b/c?.md"), hosted.hostedLiveArtifactUrl("s", "c.md", true)]).toEqual([
    "/sessions/s%2F1/live/a%20b/c%3F.md",
    "/sessions/s/live/c.md?download",
  ]);
});

it("the status bar's gauges keep their last answer when a read fails", async () => {
  daemon.on("GET /sessions", { live: 2, cap: 8 });
  const { result } = renderHook(() => useDaemonSessions());
  expect(result.current.sessions).toEqual({ live: 0, cap: 0 });
  await act(() => result.current.refresh());
  daemon.on("GET /sessions", new Status(500));
  await act(() => result.current.refresh());
  expect(result.current.sessions).toEqual({ live: 2, cap: 8 });
});

it("Interrupt asks the daemon to press the key in the lap's terminal, and closes on its answer: pressed, refused to a browser that only watches, or failed", async () => {
  /** Interrupt, with what the daemon does once the socket is up; the outcome `wait` ms later, what the daemon was asked, how the socket was closed. */
  const interrupt = async (then: (terminal: Socket) => void = () => {}, wait = 0) => {
    let outcome: unknown = "waiting";
    void interruptNode("r1", "n1", 2).then((o) => (outcome = o));
    await settle(1);
    const terminal = daemon.sockets.at(-1)!;
    then(terminal);
    await settle(wait);
    return [outcome, terminal.received, terminal.closedWith];
  };
  const ASKED = ['{"type":"interrupt"}'];
  const pressed = { type: "interrupted", sent: true };
  const notPressed = { type: "interrupted", sent: false };
  const failed = (why: string, sure = true) => ({ kind: "failed", message: `${why}: the agent ${sure ? "was not" : "may not have been"} interrupted` });
  const spectator = { type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } };

  expect(await interrupt((t) => t.say(pressed))).toEqual([{ kind: "sent" }, ASKED, 1000]);
  expect(daemon.sockets[0].path).toBe("/sessions/pdo-r1-n1-iter-2/pty?poste=me");
  expect(await interrupt((t) => (t.print("$ "), t.say("noise"), t.say("null"), t.say({ type: "role", role: "pilot", spectators: 1 }), t.say(pressed)))).toEqual([{ kind: "sent" }, ASKED, 1000]);
  expect(await interrupt((t) => (t.say(spectator), t.say("noise"), t.say(notPressed)))).toEqual([
    { kind: "refused", message: "Read-only — another browser has control. Take control from the terminal bar." },
    ASKED,
    1000,
  ]);
  expect(await interrupt((t) => (t.say({ type: "role", role: "solo", read_only: "Only its owner may type." }), t.say(notPressed)))).toEqual([{ kind: "refused", message: "Only its owner may type." }, ASKED, 1000]);
  expect(await interrupt((t) => t.say(notPressed))).toEqual([failed("The agent's terminal refused the key"), ASKED, 1000]);
  // A Runner far away takes its time: the socket stays open until the key is known pressed, 12 s at most.
  expect(await interrupt(undefined, 11_990)).toEqual(["waiting", ASKED, null]);
  expect(await interrupt(undefined, 12_000)).toEqual([failed("The terminal did not answer", false), ASKED, 1000]);
  expect(await interrupt((t) => t.end())).toEqual([failed("The terminal closed before answering", false), ASKED, null]);
  daemon.refuses = () => true;
  expect((await interrupt())[0]).toEqual(failed("The terminal is not reachable"));
  // It never opens.
  daemon.refuses = () => false;
  vi.spyOn(Socket.prototype, "open").mockImplementation(() => {});
  expect((await interrupt(undefined, 4_990))[0]).toBe("waiting");
  expect((await interrupt(undefined, 5_000))[0]).toEqual(failed("The terminal did not answer"));
});
