import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Listener<T> = (value: T) => void;
class FakeSocket {
  static last: FakeSocket | null = null;
  sent: unknown[] = [];
  closed = false;
  state = "connexion";
  messages: Listener<string | ArrayBuffer>[] = [];
  states: Listener<string>[] = [];
  path: string;
  constructor(path: string) {
    this.path = path;
    FakeSocket.last = this;
  }
  send(data: unknown) {
    this.sent.push(data);
    return true;
  }
  onMessage(l: Listener<string | ArrayBuffer>) {
    this.messages.push(l);
    return () => {};
  }
  onState(l: Listener<string>) {
    this.states.push(l);
    return () => {};
  }
  close() {
    this.closed = true;
  }
  open() {
    this.state = "ouvert";
    this.states.forEach((l) => l("ouvert"));
  }
  say(text: string) {
    this.messages.forEach((l) => l(text));
  }
}
vi.mock("../../shared/http/probedSocket", () => ({
  openProbedSocket: (path: string) => new FakeSocket(path),
}));

const { interruptNode, INTERRUPT_FRAME } = await import("./interrupt");

beforeEach(() => {
  vi.useFakeTimers();
  FakeSocket.last = null;
});
afterEach(() => vi.useRealTimers());

const SPECTATOR = JSON.stringify({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } });
const answer = (sent: boolean) => JSON.stringify({ sent, type: "interrupted" });

describe("interruptNode", () => {
  it("asks the daemon to interrupt the node's session, and lets go only once it answered", async () => {
    const done = interruptNode("r1", "n1", 2);
    const socket = FakeSocket.last!;
    expect(socket.path).toMatch(/^\/sessions\/pdo-r1-n1-iter-2\/pty\?poste=/);
    socket.open();
    expect(socket.sent).toEqual([INTERRUPT_FRAME]);
    // A slow Runner: the socket stays open until the key is known pressed.
    await vi.advanceTimersByTimeAsync(9_000);
    expect(socket.closed).toBe(false);
    socket.say(answer(true));
    expect(await done).toEqual({ kind: "sent" });
    expect(socket.closed).toBe(true);
  });

  it("is refused when another browser has control", async () => {
    const done = interruptNode("r1", "n1", 1);
    const socket = FakeSocket.last!;
    socket.open();
    socket.say(SPECTATOR);
    socket.say(answer(false));
    expect((await done).kind).toBe("refused");
    expect(socket.closed).toBe(true);
  });

  it("fails when the terminal refused the key", async () => {
    const done = interruptNode("r1", "n1", 1);
    FakeSocket.last!.open();
    FakeSocket.last!.say(answer(false));
    expect(await done).toMatchObject({ kind: "failed" });
  });

  it("fails when the daemon never answers", async () => {
    const done = interruptNode("r1", "n1", 1);
    FakeSocket.last!.open();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(await done).toMatchObject({ kind: "failed" });
    expect(FakeSocket.last!.closed).toBe(true);
  });

  it("fails when the connection never opens", async () => {
    const done = interruptNode("r1", "n1", 1);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(await done).toMatchObject({ kind: "failed" });
    expect(FakeSocket.last!.closed).toBe(true);
  });
});
