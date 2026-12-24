import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { e2eDaemonEnv, e2eRoot } from "../e2e-home";
import { gitconfig } from "./repository";

// A real daemon for one Playwright worker: its own port, home, tmux server and database.
// Nothing is shared with another worker nor with the machine's own PDO, so the files of the
// suite run at the same time and a journey may restart its daemon.

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(HERE, "..", "..", "..");

/** The binary under test: `PDO_E2E_BIN`, else the one build.ts has just built. */
export function pdoBinary(env: NodeJS.ProcessEnv = process.env): string {
  if (env.PDO_E2E_BIN) return path.resolve(env.PDO_E2E_BIN);
  const target = env.CARGO_TARGET_DIR ? path.resolve(REPO_ROOT, env.CARGO_TARGET_DIR) : path.join(REPO_ROOT, "target");
  return path.join(target, "debug", "pdo");
}

export class Daemon {
  readonly root: string;
  readonly home: string;
  readonly url: string;
  private process: ChildProcess | null = null;
  private log = "";
  /** Set once the daemon went away under an open page: the browser logs its failed calls. */
  wasDown = false;

  constructor(
    readonly port: number,
    private readonly extraEnv: Record<string, string> = {},
  ) {
    this.root = e2eRoot(port);
    this.home = path.join(this.root, "home");
    this.url = `http://127.0.0.1:${port}`;
  }

  /** What the daemon and every command run beside it see: the fake `claude`, and nothing of the machine's own agents. */
  get env(): Record<string, string> {
    const bin = path.join(this.root, "bin");
    const tools = `${bin}:/usr/local/bin:/usr/bin:/bin:/opt/homebrew/bin`;
    const inherited = e2eDaemonEnv(process.env, this.home);
    delete inherited.TMUX;
    delete inherited.TMUX_PANE;
    return {
      ...inherited,
      PATH: tools,
      PDO_HARNESS_PROBE_PATH: tools,
      TMUX_TMPDIR: this.root,
      PDO_BIND: "127.0.0.1",
      PDO_PRICE_SYNC: "off",
      PDO_UPDATE_CHECK: "off",
      PDO_EXTENSION_DEFAULT_SOURCES: "off",
      ...this.extraEnv,
    };
  }

  /** A fresh home, then the daemon in it. */
  async create(): Promise<void> {
    fs.rmSync(this.root, { recursive: true, force: true });
    const cwd = path.join(this.home, ".pdo", "app");
    fs.mkdirSync(cwd, { recursive: true });
    fs.writeFileSync(path.join(this.home, ".gitconfig"), gitconfig);
    const bin = path.join(this.root, "bin");
    fs.mkdirSync(bin);
    fs.symlinkSync(path.join(HERE, "agent", "claude"), path.join(bin, "claude"));
    fs.symlinkSync(process.execPath, path.join(bin, "node"));
    fs.symlinkSync(pdoBinary(), path.join(bin, "pdo"));
    await this.start();
  }

  async start(): Promise<void> {
    const child = spawn(pdoBinary(), ["daemon", "--port", String(this.port)], {
      cwd: path.join(this.home, ".pdo", "app"),
      env: this.env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    this.process = child;
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (text) => (this.log += text));
    const deadline = Date.now() + 30_000;
    for (;;) {
      if (child.exitCode !== null || Date.now() > deadline) {
        throw new Error(`the daemon did not start on port ${this.port}:\n${this.log.slice(-4_000)}`);
      }
      // A daemon that asks to sign in is started too.
      if (await fetch(`${this.url}/runs`).then((answer) => answer.ok || answer.status === 401, () => false)) return;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  }

  /** Stops the daemon and leaves the agents' sessions alive, as a restart of the service does. */
  async stop(signal: NodeJS.Signals = "SIGTERM"): Promise<void> {
    const child = this.process;
    this.process = null;
    this.wasDown = true;
    if (!child || child.exitCode !== null) return;
    const gone = new Promise((resolve) => child.once("exit", resolve));
    child.kill(signal);
    const late = setTimeout(() => child.kill("SIGKILL"), 5_000);
    await gone;
    clearTimeout(late);
  }

  async restart(): Promise<void> {
    await this.stop();
    await this.start();
  }

  async destroy(): Promise<void> {
    await this.stop();
    this.tmux("kill-server");
    fs.rmSync(this.root, { recursive: true, force: true, maxRetries: 5, retryDelay: 50 });
  }

  /** The agents' tmux server. "" when it answers an error (no server, no such session). */
  tmux(...args: string[]): string {
    try {
      return execFileSync("tmux", ["-L", `pdo-${this.port}`, ...args], { env: this.env, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
    } catch {
      return "";
    }
  }

  /** What the terminal of the node `name` shows, read in tmux: the page may be cut off from it. */
  screen(name: string): string {
    const session = this.tmux("list-sessions", "-F", "#S").split("\n").find((s) => s.includes(`-${name}-iter-`));
    return session ? this.tmux("capture-pane", "-p", "-J", "-t", session) : "";
  }

  /** The `pdo` command line, as its user runs it in a terminal. */
  pdo(...args: string[]): string {
    return execFileSync(pdoBinary(), args, { env: { ...this.env, PDO_DAEMON_URL: this.url }, encoding: "utf8" });
  }

  /** Lets the agents that wait at `gate <name>` go on. */
  openGate(name: string): void {
    fs.mkdirSync(path.join(this.home, "gates"), { recursive: true });
    fs.writeFileSync(path.join(this.home, "gates", name), "");
  }

  get output(): string {
    return this.log;
  }
}
