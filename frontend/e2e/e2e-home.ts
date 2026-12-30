import os from "node:os";
import path from "node:path";

// The e2e daemon's home (CORE-589). The suite never writes into the real
// `~/.pdo`: its daemon and its specs share one temporary home, removed when the
// daemon stops (e2e-daemon.mjs) and wiped again at the next start. The only
// file of `frontend/e2e/` allowed to read the real home (home-guard.test.ts).

/** The port of the e2e daemon, as playwright.config reads it. */
export function e2ePort(env: NodeJS.ProcessEnv = process.env): number {
  return Number(env.PDO_E2E_PORT ?? 5273);
}

/** The folder the e2e daemon on `port` keeps everything in, removed whole. */
export function e2eRoot(port: number, tmpRoot: string = os.tmpdir()): string {
  return path.join(tmpRoot, `pdo-e2e-${port}`);
}

/**
 * The e2e daemon's `HOME` on `port`. Deterministic per port: the config, the
 * workers, the specs and a reused daemon all name the same one.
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
 * The config's own values (`PDO_SESSION_CAP`...) are set after this env.
 */
export const KEPT_PDO_VARS = [
  "PDO_FRONTEND_DIST",
  "PDO_SKIP_FRONTEND_BUILD",
  "PDO_FRONTEND_EMBED_DIR",
  "PDO_E2E_PORT",
  "PDO_HARNESS_PROBE_PATH",
];

/**
 * What a PDO node hands its session: its `PDO_*`, and the git settings and
 * credentials of its host (`GIT_CONFIG_*`, `GIT_ASKPASS`...), dropped whole.
 */
function inheritedNodeVar(key: string): boolean {
  return key.startsWith("GIT_") || (key.startsWith("PDO_") && !KEPT_PDO_VARS.includes(key));
}

/**
 * The git identity of the e2e daemon's commits. The CI's runner has one only
 * in the `GIT_*` dropped above: without it, `pdo complete` cannot commit.
 */
const E2E_GIT_IDENTITY = {
  GIT_AUTHOR_NAME: "PDO E2E",
  GIT_AUTHOR_EMAIL: "e2e@pdo.invalid",
  GIT_COMMITTER_NAME: "PDO E2E",
  GIT_COMMITTER_EMAIL: "e2e@pdo.invalid",
};

/**
 * The variable the config hands `e2e-daemon.mjs` the daemon's environment in,
 * as JSON (CORE-596). Playwright starts the `webServer` with
 * `{ ...process.env, ...webServer.env }`: a key dropped from `webServer.env`
 * comes back from the runner's own environment. The wrapper runs the daemon
 * with this environment only.
 */
export const DAEMON_ENV_VAR = "E2E_DAEMON_ENV";

/**
 * The e2e daemon's environment: `env` (left untouched) with `HOME` set to
 * `home` and a git identity of its own, without the inherited node `PDO_*` and
 * `GIT_*`. The toolchains stay the real ones (cargo builds the daemon, corepack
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
    ...E2E_GIT_IDENTITY,
    HOME: home,
    CARGO_HOME: env.CARGO_HOME ?? path.join(realHome, ".cargo"),
    RUSTUP_HOME: env.RUSTUP_HOME ?? path.join(realHome, ".rustup"),
    COREPACK_HOME: env.COREPACK_HOME ?? path.join(cacheHome, "node", "corepack"),
    // The harnesses are probed through a login shell, which the fresh home
    // gives no rc file: the caller's PATH instead.
    PDO_HARNESS_PROBE_PATH: env.PDO_HARNESS_PROBE_PATH ?? env.PATH ?? "",
  };
}

/**
 * The real git configuration files, each with where it goes in the e2e home
 * (`<from>=<to>`, `to` relative to it): the caller's git settings, except the
 * identity, which `E2E_GIT_IDENTITY` sets.
 */
export function realGitconfigs(env: NodeJS.ProcessEnv = process.env): string[] {
  const realHome = env.HOME ?? os.homedir();
  const configHome = env.XDG_CONFIG_HOME ?? path.join(realHome, ".config");
  return [
    `${path.join(realHome, ".gitconfig")}=.gitconfig`,
    `${path.join(configHome, "git", "config")}=${path.join(".config", "git", "config")}`,
  ];
}
