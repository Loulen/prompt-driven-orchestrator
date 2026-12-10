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

const { interruptNode, ESCAPE_KEY } = await import("./interrupt");

beforeEach(() => {
  vi.useFakeTimers();
  FakeSocket.last = null;
});
afterEach(() => vi.useRealTimers());

describe("interruptNode", () => {
  it("presses Escape in the node's session, as the terminal would, then lets go", async () => {
    const done = interruptNode("r1", "n1", 2);
    const socket = FakeSocket.last!;
    expect(socket.path).toMatch(/^\/sessions\/pdo-r1-n1-iter-2\/pty\?poste=/);
    socket.open();
    await vi.advanceTimersByTimeAsync(600);
    expect(await done).toEqual({ kind: "sent" });
    expect(socket.sent).toEqual([ESCAPE_KEY]);
    expect(socket.closed).toBe(true);
  });

  it("sends nothing when another browser has control", async () => {
    const done = interruptNode("r1", "n1", 1);
    const socket = FakeSocket.last!;
    socket.open();
    socket.say(JSON.stringify({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } }));
    await vi.advanceTimersByTimeAsync(600);
    const outcome = await done;
    expect(outcome.kind).toBe("refused");
    expect(socket.sent).toEqual([]);
    expect(socket.closed).toBe(true);
  });

  it("fails when the connection never opens", async () => {
    const done = interruptNode("r1", "n1", 1);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(await done).toMatchObject({ kind: "failed" });
    expect(FakeSocket.last!.closed).toBe(true);
  });
});
