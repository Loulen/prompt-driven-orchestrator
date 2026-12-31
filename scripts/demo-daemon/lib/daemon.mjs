// Start and stop a demo daemon (`make demo-daemon` / `make demo-daemon-stop`):
// the branch's `pdo daemon`, or the demo daemon of the test extension
// (`crates/pdo/tests/demo_daemon.rs`), on a port the caller names, under a
// fresh HOME in /tmp/pdo-demo-<port> (lib/env.mjs).
//
// The start writes a pidfile; the stop reaches nothing the pidfile does not
// name: the pid it holds, the tmux server of the socket `pdo-<port>`, and the
// processes still running under the demo HOME. A pidfile whose live pid does
// not run under the demo HOME stops nothing. Never the default tmux server,
// never the user's daemon.

import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { HARNESS_AUTH, stageCredentials } from "../../readme-media/lib/credentials.mjs";
import { isAlive, sleep, teardownState } from "../../readme-media/lib/demo-instance.mjs";
import { demoEnv, demoPaths, TMUX_VARS } from "./env.mjs";

/** The files staged into the demo HOME, listed for the stop's wipe. */
const STAGED_LIST = "credentials.txt";
const READY_TIMEOUT_MS = 60_000;

/** Where the journeys put their target repos (`docs/agents/run-scenario.md`):
 *  trusted by the harnesses that ask, so no trust dialog stops a node. */
const TRUSTED_DIRS = ["/tmp"];

/** Copy the auth files of every harness this machine has into `demoHome`;
 *  never a link, never a write to `hostHome`. Returns the files staged. */
export function stageHarnessCredentials({ hostHome, demoHome, derive = true }) {
  return stageCredentials({ harnesses: Object.keys(HARNESS_AUTH), hostHome, demoHome, trustedDirs: TRUSTED_DIRS, derive });
}

/** The variables claude reads a login from, when not from its credentials file. */
const CLAUDE_LOGIN_VARS = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"];

/** What to tell the caller when claude has no login in the demo HOME (no
 *  staged credentials file) nor in the daemon's `env` (no filled variable):
 *  every agent node would read « Not logged in », unless claude keeps its
 *  login outside HOME (the macOS Keychain). `null` when it has one. A
 *  variable set but empty (a host that keeps the login from its agents'
 *  commands) gives no login. */
export function claudeLoginWarning({ demoHome, env }) {
  if (fs.existsSync(path.join(demoHome, ".claude", ".credentials.json"))) return null;
  if (CLAUDE_LOGIN_VARS.some((key) => (env[key] ?? "") !== "")) return null;
  return (
    "warning: no claude login for the demo nodes: no ~/.claude/.credentials.json on this host " +
    `and none of ${CLAUDE_LOGIN_VARS.join(", ")} filled. Unless claude finds its login elsewhere (the macOS Keychain), ` +
    "every claude node will read « Not logged in »: " +
    "pass one through DEMO_ENV, or play the node's work by hand in its session"
  );
}

/**
 * Start a demo daemon on `port`. `testExt`: the test extension's demo daemon
 * instead of the bare one. `extra`: variables set explicitly on the daemon.
 * `bind`: the address it listens on (`demoEnv`), loopback unless given.
 * `build`: run cargo's incremental build of `pdo` first, so a branch that moved
 * since the last build is not tested on a stale binary (false: build only if
 * the binary is missing). Another demo may start on `port` during that build:
 * the port is checked again after it, before its folder is wiped. Resolves to
 * `{ url, pdo, pid, paths, env }`.
 */
export async function startDemo({ port, testExt = false, defaultSources = false, extra = {}, bind, build = true, repoRoot, tmpRoot = "/tmp", env = process.env, log = console.log }) {
  const paths = demoPaths(port, tmpRoot);
  await refuseTaken(port, paths);
  if (await portBlocked(port)) {
    throw new Error(`port ${port} is blocked by fetch and the browsers (a "bad port" of the Fetch standard), nobody could open the demo: pick another (6400 to 6999)`);
  }

  const pdo = path.join(targetDir(repoRoot, env), "debug", "pdo");
  if (build || !fs.existsSync(pdo)) {
    log(`building ${pdo} (incremental)`);
    execFileSync("cargo", ["build", "-p", "pdo-daemon", "--bin", "pdo"], { cwd: repoRoot, env, stdio: ["ignore", "inherit", "inherit"] });
  }
  // `IT_HOST_ENV_SCRUBBED`, this process's PID as the spawned binary's parent:
  // the `it` binary keeps the `PDO_*` set here instead of stripping them as a
  // node's (crates/pdo/tests/common/host_env.rs).
  const [command, args, own] = testExt
    ? [testExtensionBinary(repoRoot, env), ["demo_daemon::demo_daemon", "--exact", "--ignored", "--nocapture"], { PDO_DEMO_PORT: String(port), PDO_DEMO_ROOT: paths.cwd, IT_HOST_ENV_SCRUBBED: String(process.pid) }]
    : [pdo, ["daemon"], {}];

  const { child, daemonEnv } = await claimed(port, paths, () => {
    fs.rmSync(paths.root, { recursive: true, force: true });
    for (const dir of [paths.home, paths.cwd, paths.bin]) fs.mkdirSync(dir, { recursive: true });
    fs.symlinkSync(pdo, path.join(paths.bin, "pdo"));
    const staged = stageHarnessCredentials({ hostHome: env.HOME, demoHome: paths.home });
    fs.writeFileSync(path.join(paths.root, STAGED_LIST), staged.map((file) => `${file}\n`).join(""));

    const daemonEnv = demoEnv({ env, paths, port, bind, defaultSources, extra: { ...extra, ...own } });
    const loginWarning = claudeLoginWarning({ demoHome: paths.home, env: daemonEnv });
    if (loginWarning) log(loginWarning);
    const logFile = fs.openSync(paths.log, "a");
    const child = spawn(command, args, { cwd: paths.cwd, env: daemonEnv, detached: true, stdio: ["ignore", logFile, logFile] });
    fs.closeSync(logFile);
    child.unref();
    fs.writeFileSync(paths.pidfile, `${child.pid}\n`);
    return { child, daemonEnv };
  });

  const url = `http://127.0.0.1:${port}`;
  try {
    await waitReady(url, child.pid, paths.log);
  } catch (error) {
    const tail = readTail(paths.log);
    stopDemo({ port, tmpRoot, keep: true, log });
    throw new Error(`${error.message}\n--- ${paths.log} (kept) ---\n${tail}`);
  }
  return { url, pdo, pid: child.pid, paths, env: daemonEnv };
}

/** Refuse a port a demo daemon runs on, or anything else listens on. */
async function refuseTaken(port, paths) {
  const running = readPid(paths.pidfile);
  if (running && isAlive(running)) {
    throw new Error(`a demo daemon is already running on port ${port} (pid ${running}): make demo-daemon-stop PORT=${port}`);
  }
  if (!(await portFree(port))) throw new Error(`port ${port} is taken: pick another (6400 to 6999)`);
}

/**
 * Run `start`, which wipes the demo folder of `port` and writes the new pidfile,
 * with the port to itself: checked under the port's lock, a file beside the
 * folder. From two starts at once, the second reads the first's lock or its
 * pidfile, and wipes nothing. `start` is synchronous and short, so only a
 * process killed inside it leaves a lock: it is then removed by hand, never
 * taken over, which would reopen the race.
 */
async function claimed(port, paths, start) {
  try {
    fs.writeFileSync(paths.lock, `${process.pid}\n`, { flag: "wx" });
  } catch (error) {
    if (error.code !== "EEXIST") throw error;
    throw new Error(`another demo daemon is starting on port ${port} (pid ${readPid(paths.lock)}): pick another port, or remove ${paths.lock} if that process is gone`);
  }
  try {
    await refuseTaken(port, paths);
    return start();
  } finally {
    fs.rmSync(paths.lock, { force: true });
  }
}

/**
 * Copy the host's harness auth into the running demo daemon of `port` again.
 * A login the host refreshes retires the token the demo HOME was given at the
 * start (claude rotates it), and its nodes then read « Login expired ». Only
 * the token files are copied: the configs the demo wrote to (a folder trusted
 * during the journey) are kept. The files staged are added to the stop's wipe
 * list. Refuses a port without a pidfile. Returns the files staged.
 */
export function resyncDemo({ port, tmpRoot = "/tmp", hostHome = process.env.HOME }) {
  const paths = demoPaths(port, tmpRoot);
  if (readPid(paths.pidfile) === null) {
    throw new Error(`no demo daemon on port ${port}: ${paths.pidfile} does not exist (nothing copied)`);
  }
  const staged = stageHarnessCredentials({ hostHome, demoHome: paths.home, derive: false });
  const list = path.join(paths.root, STAGED_LIST);
  const listed = new Set([...readLines(list), ...staged]);
  fs.writeFileSync(list, [...listed].map((file) => `${file}\n`).join(""));
  return staged;
}

/**
 * Stop the demo daemon of `port`. Refuses a port without a pidfile. `keep`
 * leaves the demo folder (logs) in place, auth files wiped.
 */
export function stopDemo({ port, tmpRoot = "/tmp", keep = false, log = console.log }) {
  const paths = demoPaths(port, tmpRoot);
  const pid = readPid(paths.pidfile);
  if (pid === null) throw new Error(`no demo daemon on port ${port}: ${paths.pidfile} does not exist (nothing stopped)`);
  let daemonPid = null;
  if (isAlive(pid)) {
    if (!runsUnder(pid, paths.home)) {
      throw new Error(
        `pid ${pid} of ${paths.pidfile} is not the demo daemon (its HOME is not ${paths.home}): nothing stopped. Check it, then remove the pidfile by hand`,
      );
    }
    daemonPid = pid;
  }
  // teardownState runs `tmux -L pdo-<port> kill-server` with this process's
  // environment: without TMUX nor TMUX_PANE, as the daemon was started.
  for (const key of TMUX_VARS) delete process.env[key];
  const authFiles = readLines(path.join(paths.root, STAGED_LIST));
  teardownState({ port, root: paths.root, home: paths.home, daemonPid, authFiles, keep }, log);
  fs.rmSync(paths.pidfile, { force: true });
}

function readPid(file) {
  try {
    const pid = Number(fs.readFileSync(file, "utf8").trim());
    return Number.isInteger(pid) && pid > 0 ? pid : 0;
  } catch {
    return null;
  }
}

function readLines(file) {
  try {
    return fs.readFileSync(file, "utf8").split("\n").filter(Boolean);
  } catch {
    return [];
  }
}

function readTail(file) {
  try {
    return fs.readFileSync(file, "utf8").split("\n").slice(-30).join("\n");
  } catch {
    return "(no log)";
  }
}

/** The process runs under the demo HOME. Without procfs (macOS), the pidfile is trusted. */
function runsUnder(pid, home) {
  let environ;
  try {
    environ = fs.readFileSync(`/proc/${pid}/environ`, "utf8");
  } catch {
    return !fs.existsSync("/proc/self");
  }
  return environ.split("\0").includes(`HOME=${home}`);
}

function targetDir(repoRoot, env) {
  return env.CARGO_TARGET_DIR ? path.resolve(repoRoot, env.CARGO_TARGET_DIR) : path.join(repoRoot, "target");
}

/** The `it` test binary that holds the test extension's demo daemon, built if needed. */
function testExtensionBinary(repoRoot, env) {
  const out = execFileSync("cargo", ["test", "-p", "pdo-daemon", "--test", "it", "--no-run", "--message-format=json-render-diagnostics"], {
    cwd: repoRoot,
    env,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
    stdio: ["ignore", "pipe", "inherit"],
  });
  for (const line of out.split("\n")) {
    if (!line.startsWith("{")) continue;
    const message = JSON.parse(line);
    if (message.reason === "compiler-artifact" && message.target?.name === "it" && message.executable) return message.executable;
  }
  throw new Error("cargo built no `it` test binary for pdo-daemon");
}

function portFree(port) {
  return new Promise((resolve) => {
    const server = net.createServer();
    server.once("error", () => resolve(false));
    server.listen(port, "127.0.0.1", () => server.close(() => resolve(true)));
  });
}

/** `fetch` refuses the port whatever listens on it, as the browsers do (the
 *  « bad ports » of the Fetch standard, 6667 for one): it answers without
 *  opening a connection. Asked to `fetch` itself, so no list to keep here. */
export async function portBlocked(port) {
  try {
    await fetch(`http://127.0.0.1:${port}/`, { method: "HEAD" });
    return false;
  } catch (error) {
    return error.cause?.message === "bad port";
  }
}

async function waitReady(url, pid, logPath) {
  const deadline = Date.now() + READY_TIMEOUT_MS;
  let lastError = null;
  while (Date.now() < deadline) {
    if (!isAlive(pid)) throw new Error(`the demo daemon exited during startup — see ${logPath}`);
    try {
      if ((await fetch(`${url}/pipelines`)).ok) return;
    } catch (error) {
      lastError = error;
    }
    await sleep(250);
  }
  throw new Error(`the demo daemon is not ready after ${READY_TIMEOUT_MS / 1000} s: ${lastError?.message ?? "no answer"}`);
}
