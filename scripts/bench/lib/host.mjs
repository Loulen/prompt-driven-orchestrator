// What the benches of scripts/bench/ do to the machine: git, a throwaway worktree
// (removed even on failure or Ctrl-C), a shell line timed and logged, the
// environment of the measures. The sequences (lib/bench.mjs, lib/diffbench.mjs,
// lib/replay.mjs) receive these through `ops`, so they are tested without them.

import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// The environment of the measures: the caller's, without what would steer them
// elsewhere (a PDO node's PDO_*, a cache wrapper or target dir of the caller's,
// the MAKEFLAGS that would hand the bench's own variables to the measured `make`).
const KEEP_PDO = new Set(["PDO_FRONTEND_DIST", "PDO_SKIP_FRONTEND_BUILD"]);
const DROPPED = ["RUSTC_WRAPPER", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "MAKEFLAGS", "MFLAGS", "MAKELEVEL", "MAKEOVERRIDES"];

/** `env` without what would steer a measure elsewhere. */
export function measureEnv(env) {
  return Object.fromEntries(
    Object.entries(env).filter(
      ([k]) => !(k.startsWith("PDO_") && !KEEP_PDO.has(k)) && !k.startsWith("SCCACHE_") && !DROPPED.includes(k),
    ),
  );
}

/**
 * The host of a bench named `name` (its messages), on the repository `root`.
 * `onSignal()` runs before the worktree goes, on Ctrl-C.
 */
export function createHost({ root, name, onSignal = async () => {} }) {
  const env = measureEnv(process.env);
  let current = null; // the measure in flight, killed on Ctrl-C
  let worktree = null;

  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "pipe"] }).trim();
  const tryRun = (cmd, args, runEnv = process.env) => {
    try {
      return execFileSync(cmd, args, { encoding: "utf8", env: runEnv, stdio: ["ignore", "pipe", "ignore"] }).trim();
    } catch {
      return null;
    }
  };

  // Never throws: a leftover is reported, so the cleanup still reaches the next step.
  function removeWorktree(dir) {
    if (!dir) return;
    tryRun("git", ["-C", root, "worktree", "remove", "--force", dir]);
    try {
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
    } catch (err) {
      console.error(`${name}: could not remove ${dir}: ${err.message}; remove it by hand`);
    }
    tryRun("git", ["-C", root, "worktree", "prune"]);
    if (worktree === dir) worktree = null;
  }

  /** A detached worktree at `ref`, in a fresh temporary folder: `{ dir, sha }`. */
  function addWorktree(ref) {
    const sha = git("rev-parse", "--verify", `${ref}^{commit}`);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), `pdo-bench-${sha.slice(0, 8)}-`));
    worktree = dir;
    try {
      git("worktree", "add", "--detach", dir, sha);
    } catch (err) {
      removeWorktree(dir);
      throw err;
    }
    return { dir, sha };
  }

  /** Stops the measure in flight (its whole process group) and waits for it, SIGKILL after 10 s. */
  async function stopCurrent() {
    const child = current;
    if (!child) return;
    const closed = new Promise((resolve) => child.once("close", resolve));
    const kill = (sig) => {
      try {
        process.kill(-child.pid, sig);
      } catch {}
    };
    kill("SIGTERM");
    const timer = setTimeout(() => kill("SIGKILL"), 10_000);
    await closed;
    clearTimeout(timer);
  }

  /** Runs `line` under bash in `dir`, its output appended to `logFile`; resolves `{ code, output, seconds }`. */
  function bash(dir, line, runEnv = env, logFile = null) {
    return new Promise((resolve) => {
      const t0 = process.hrtime.bigint();
      const seconds = () => Number(process.hrtime.bigint() - t0) / 1e9;
      const child = spawn("bash", ["-c", line], { cwd: dir, env: runEnv, detached: true, stdio: ["ignore", "pipe", "pipe"] });
      current = child;
      const log = logFile ? fs.createWriteStream(logFile, { flags: "a" }) : null;
      let output = "";
      const keep = (chunk) => {
        log?.write(chunk);
        output = (output + chunk).slice(-4_000_000);
      };
      child.stdout.on("data", keep);
      child.stderr.on("data", keep);
      child.on("error", (err) => resolve({ code: 127, output: `${output}\n${err.message}`, seconds: seconds() }));
      child.on("close", (code, signal) => {
        current = null;
        log?.end();
        resolve({ code: code ?? (signal ? 128 : 1), output, seconds: seconds() });
      });
    });
  }

  let stopping = false;
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
    process.on(signal, async () => {
      if (stopping) return;
      stopping = true;
      await stopCurrent();
      await onSignal();
      removeWorktree(worktree);
      console.error(`${name}: ${signal}, worktree removed`);
      process.exit(130);
    });
  }

  const freeGb = (dir) => {
    const s = fs.statfsSync(dir ?? worktree ?? root);
    return (s.bavail * s.bsize) / 1e9;
  };

  return { env, git, tryRun, bash, addWorktree, removeWorktree, freeGb, worktree: () => worktree };
}

/** The ISO date of now, to the second. */
export const isoNow = () => new Date().toISOString().replace(/\.\d+Z$/, "Z");

/** Writes `markdown` to `out` (relative to `root`), creating its folder. */
export function writeTable(root, out, markdown) {
  const file = path.resolve(root, out);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, markdown);
  return path.relative(root, file);
}
