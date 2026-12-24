import os from "node:os";
import path from "node:path";

// The home of a test's daemon (CORE-589). No browser test writes into the real
// `~/.pdo`: a daemon and the specs it serves share one temporary home, named
// after its port and removed when it stops (world/daemon.ts). The only file of
// `frontend/e2e/` allowed to read the real home (home-guard.test.ts).

/** The first port of the daemons: each worker adds its own number to it. */
export function e2ePort(env: NodeJS.ProcessEnv = process.env): number {
  return Number(env.PDO_E2E_PORT ?? 5273);
}

/** The folder the e2e daemon on `port` keeps everything in, removed whole. */
export function e2eRoot(port: number, tmpRoot: string = os.tmpdir()): string {
  return path.join(tmpRoot, `pdo-e2e-${port}`);
}

/**
 * The `HOME` of the daemon on `port`. Deterministic per port: the daemon and the specs name the
 * same one.
 */
export function e2eHome(port: number, tmpRoot: string = os.tmpdir()): string {
  return path.join(e2eRoot(port, tmpRoot), "home");
}

/** Each would lead the daemon or a harness back to the real home. */
const REAL_HOME_VARS = [
  "CLAUDE_CONFIG_DIR",
  "XDG_CONFIG_HOME",
  "XDG_DATA_HOME",
  "XDG_STATE_HOME",
  "XDG_CACHE_HOME",
];

/**
 * The only inherited `PDO_*` the e2e daemon keeps (CORE-596): the build knobs
 * (the Makefile's list, `crates/pdo/tests/common/host_env.rs`) and the
 * harness's own. Every other one came from a PDO node running Playwright
 * (`PDO_TOKEN`, `PDO_DAEMON_URL`, `PDO_RUN_ID`, `PDO_NODE_ID`,
 * `PDO_DAEMON_NO_CLEANUP`...) and would lead the daemon back to the real
 * instance. An allow-list: a new node variable is dropped with no change here.
 * A test's own values (`PDO_SESSION_CAP`...) are set after this env.
 */
export const KEPT_PDO_VARS = [
  "PDO_FRONTEND_DIST",
  "PDO_SKIP_FRONTEND_BUILD",
  "PDO_FRONTEND_EMBED_DIR",
  "PDO_E2E_PORT",
  "PDO_HARNESS_PROBE_PATH",
];

function inheritedNodeVar(key: string): boolean {
  return key.startsWith("PDO_") && !KEPT_PDO_VARS.includes(key);
}

/**
 * The e2e daemon's environment: `env` (left untouched) with `HOME` set to
 * `home`, without the inherited node `PDO_*`. The toolchains stay the real ones (cargo builds the daemon, corepack
 * runs pnpm for its UI), resolved from the real home when not set.
 */
export function e2eDaemonEnv(env: NodeJS.ProcessEnv, home: string): Record<string, string> {
  const realHome = env.HOME ?? os.homedir();
  const cacheHome = env.XDG_CACHE_HOME ?? path.join(realHome, ".cache");
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(env)) {
    if (value === undefined || REAL_HOME_VARS.includes(key) || inheritedNodeVar(key)) continue;
    out[key] = value;
  }
  return {
    ...out,
    HOME: home,
    CARGO_HOME: env.CARGO_HOME ?? path.join(realHome, ".cargo"),
    RUSTUP_HOME: env.RUSTUP_HOME ?? path.join(realHome, ".rustup"),
    COREPACK_HOME: env.COREPACK_HOME ?? path.join(cacheHome, "node", "corepack"),
    // The harnesses are probed through a login shell, which the fresh home
    // gives no rc file: the caller's PATH instead.
    PDO_HARNESS_PROBE_PATH: env.PDO_HARNESS_PROBE_PATH ?? env.PATH ?? "",
  };
}
