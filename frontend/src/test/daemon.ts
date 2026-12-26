import { act } from "@testing-library/react";
import { vi } from "vitest";

/**
 * A daemon in memory behind `fetch` and `WebSocket`: a scenario crosses the real API
 * clients, the real probed sockets and the real stores, and reads what was sent.
 */

/** One request the page made: `POST /sessions/s1/attach`, its query (a repeated name has its values joined by a comma), its body. */
export interface Asked {
  method: string;
  path: string;
  query: Record<string, string>;
  body: unknown;
}
type Answer = unknown | ((asked: Asked) => unknown);

/** An answer that is not a `200`: its status and its body. */
export class Status {
  readonly status: number;
  readonly body: unknown;
  constructor(status: number, body: unknown = {}) {
    this.status = status;
    this.body = body;
  }
}
/** A refused Operation, with the sentence a person reads. */
export const refused = (sentence: string) => new Status(403, { error: "operation_refused", reason: "policy", sentence });

/** An answer that waits for its `release`. */
export function later<T>(value: T) {
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  return { answer: () => gate.then(() => value), release };
}

/** Let the page work for `ms`: promises, timers, renders. Needs the fake timers of {@link fakeDaemon}. */
export const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));

/** The daemon's end of one WebSocket the page opened. */
export class Socket extends EventTarget {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  readyState: number = Socket.CONNECTING;
  binaryType = "blob";
  /** `/sessions/s1/pty?poste=abc`. */
  readonly path: string;
  /** What the page sent: a text frame as is, keys in quotes. */
  readonly received: string[] = [];
  /** The code the page closed it with, `null` while it did not. */
  closedWith: number | null = null;

  constructor(url: string) {
    super();
    this.path = url.replace(/^wss?:\/\/[^/]+/, "");
    if (!url.startsWith(`ws://${location.host}/`)) throw new Error(`a socket to another host: ${url}`);
  }
  /** The page's side. */
  send(data: string | ArrayBuffer | ArrayBufferView) {
    if (this.readyState !== Socket.OPEN) throw new Error("sent on a socket that is not open");
    if (typeof data === "string") this.received.push(data);
    else this.received.push(JSON.stringify(String.fromCharCode(...new Uint8Array(ArrayBuffer.isView(data) ? data.buffer : data))));
  }
  close(code = 1005) {
    if (this.readyState === Socket.CLOSED) return;
    this.closedWith = code;
    this.ended(code);
  }
  /** The daemon's side: accept the socket. */
  open() {
    if (this.readyState !== Socket.CONNECTING) return;
    this.readyState = Socket.OPEN;
    this.dispatchEvent(new Event("open"));
  }
  /** The daemon's side: `1006` is a drop, `1000` an end on purpose. */
  end(code = 1006) {
    act(() => this.ended(code));
  }
  private ended(code: number) {
    this.readyState = Socket.CLOSED;
    this.dispatchEvent(Object.assign(new Event("close"), { code }));
  }
  private hear(data: string | ArrayBuffer) {
    act(() => void this.dispatchEvent(new MessageEvent("message", { data })));
  }
  /** A text frame (an object goes as JSON). */
  say(data: string | object) {
    this.hear(typeof data === "string" ? data : JSON.stringify(data));
  }
  /** Bytes of the terminal. */
  print(text: string) {
    const bytes = new TextEncoder().encode(text);
    const data = new ArrayBuffer(bytes.length); // the page's own class, not Node's
    new Uint8Array(data).set(bytes);
    this.hear(data);
  }
}

/**
 * Stand the daemon up, with fake timers (give both back with `vi.useRealTimers()`,
 * `vi.unstubAllGlobals()` and `vi.restoreAllMocks()`). `routes` answers by `"METHOD /path"`, a value or a
 * function of the request; a `*` in a path stands for one segment. An unknown route answers
 * `404` and is kept in `unknown`: a scenario ends on `expect(daemon.unknown).toEqual([])`.
 */
export function fakeDaemon(routes: Record<string, Answer> = {}) {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date", "requestAnimationFrame", "cancelAnimationFrame"] });
  vi.spyOn(Math, "random").mockReturnValue(0.5); // the backoff's jitter: the same wait at each run
  const answers = new Map<string, Answer>(Object.entries({ "GET /actors/me": { id: "anonymous" }, ...routes }));
  const asked: Asked[] = [];
  const sockets: Socket[] = [];
  const daemon = {
    /** Nothing answers any more, neither a request nor a socket. */
    down: false,
    /** The open sockets no longer get the daemon's beat, as on a half-open connection. */
    mute: false,
    /** Whether the upgrade of a socket on this path is refused. */
    refuses: (() => false) as (path: string) => boolean,
    sockets,
    unknown: [] as string[],
    /** Answer a route from now on. */
    on(route: string, answer: Answer) {
      answers.set(route, answer);
    },
    /** The requests that match, one line each, but the probes of the sockets. */
    asked: (only: RegExp = /./) =>
      asked
        .filter((a) => a.path !== "/actors/me")
        .map(({ method, path, query, body }) => {
          const search = Object.entries(query).map(([k, v]) => `${k}=${v}`);
          return `${method} ${path}${search.length ? `?${search.join("&")}` : ""}${body === undefined ? "" : ` ${JSON.stringify(body)}`}`;
        })
        .filter((line) => only.test(line)),
    /** The last socket opened under this path. */
    socket(path: string): Socket {
      const found = sockets.filter((s) => s.path.startsWith(path)).at(-1);
      if (!found) throw new Error(`no socket on ${path}: ${sockets.map((s) => s.path).join(", ") || "none"}`);
      return found;
    },
    /** A message to every page that listens on `/ws`. */
    emit: (message: object) =>
      act(async () => {
        for (const s of sockets) if (s.path.startsWith("/ws") && s.readyState === Socket.OPEN) s.say(message);
        await vi.advanceTimersByTimeAsync(0);
      }),
  };

  vi.stubGlobal("fetch", async (input: string, init: RequestInit = {}) => {
    const url = new URL(input, location.origin);
    const { method = "GET", body } = init;
    const request: Asked = {
      method,
      path: decodeURIComponent(url.pathname),
      query: Object.fromEntries([...url.searchParams.keys()].map((k) => [k, url.searchParams.getAll(k).join(",")])),
      body: typeof body === "string" ? JSON.parse(body) : (body ?? undefined),
    };
    asked.push(request);
    if (daemon.down) throw new TypeError("Failed to fetch");
    const at = `${method} ${url.pathname}`;
    const known = [...answers.keys()].reverse().find((r) => r === at || new RegExp(`^${r.replace(/[.?+]/g, "\\$&").replaceAll("*", "[^/]+")}$`).test(at));
    if (known === undefined) daemon.unknown.push(at);
    const answer = known === undefined ? new Status(404, { error: `no route ${at}` }) : answers.get(known);
    const value = await (typeof answer === "function" ? (answer as (a: Asked) => unknown)(request) : answer);
    if (value instanceof Response) return value;
    const { status, body: said } = value instanceof Status ? value : new Status(200, value);
    const text = typeof said === "string" && !(value instanceof Status);
    return new Response(text ? (said as string) : JSON.stringify(said ?? null), {
      status,
      headers: { "Content-Type": text ? "text/plain" : "application/json" },
    });
  });
  vi.stubGlobal(
    "WebSocket",
    class extends Socket {
      constructor(url: string) {
        super(url);
        sockets.push(this);
        setTimeout(() => (daemon.down || daemon.refuses(this.path) ? this.end(1006) : this.open()));
        const beat = setInterval(() => {
          if (this.readyState === Socket.CLOSED) clearInterval(beat);
          else if (this.readyState === Socket.OPEN && !daemon.mute) this.say({ type: "heartbeat" });
        }, 5_000);
      }
    },
  );
  return daemon;
}
export type FakeDaemon = ReturnType<typeof fakeDaemon>;
