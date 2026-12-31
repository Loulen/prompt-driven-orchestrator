import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { afterEach, describe, expect, it } from "vitest";

import { DAEMON_ENV_VAR, e2eDaemonEnv } from "./e2e-home";

// CORE-596: Playwright starts the `webServer` with `{ ...process.env, ...env }`
// (playwright/lib/plugins/webServerPlugin.js), so a key `e2eDaemonEnv` drops
// comes back from the runner's own environment. The wrapper runs the daemon
// with the environment the config computed, and nothing else.

const WRAPPER = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "e2e-daemon.mjs",
);
const scratch: string[] = [];

afterEach(() => {
  for (const dir of scratch.splice(0))
    fs.rmSync(dir, { recursive: true, force: true });
});

function runWrapper(envFor: (home: string) => NodeJS.ProcessEnv) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "e2e-daemon-test-"));
  scratch.push(dir);
  const root = path.join(dir, "pdo-e2e-1");
  const home = path.join(root, "home");
  const dump = path.join(dir, "env.txt");
  const result = spawnSync(
    "node",
    [WRAPPER, root, home, "--", "sh", "-c", `env > '${dump}'`],
    { env: envFor(home), encoding: "utf8" },
  );
  return { result, home, root, dump };
}

function envOf(dump: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of fs.readFileSync(dump, "utf8").split("\n")) {
    const at = line.indexOf("=");
    if (at > 0) out[line.slice(0, at)] = line.slice(at + 1);
  }
  return out;
}

describe("e2e-daemon.mjs", () => {
  it("runs the daemon with the config's environment, not the runner's", () => {
    const node = {
      PATH: process.env.PATH ?? "/usr/bin",
      PDO_TOKEN: "fake-596",
      PDO_DAEMON_URL: "http://127.0.0.1:9",
      PDO_RUN_ID: "fake-run",
      PDO_NODE_ID: "FAKE",
      PDO_SESSION_CAP: "1",
      CLAUDE_CONFIG_DIR: "/real/.claude",
      GIT_CONFIG_GLOBAL: "/run/gitconfig",
      GIT_ASKPASS: "",
      GIT_AUTHOR_NAME: "Node",
    };
    // What Playwright hands the wrapper: the runner's env under the config's.
    const { result, home, dump } = runWrapper((home) => ({
      ...node,
      [DAEMON_ENV_VAR]: JSON.stringify({
        ...e2eDaemonEnv(node, home),
        PDO_SESSION_CAP: "64",
      }),
    }));
    expect(result.status, result.stderr).toBe(0);
    const seen = envOf(dump);
    for (const key of [
      "PDO_TOKEN",
      "PDO_DAEMON_URL",
      "PDO_RUN_ID",
      "PDO_NODE_ID",
      "CLAUDE_CONFIG_DIR",
      "GIT_CONFIG_GLOBAL",
      "GIT_ASKPASS",
      DAEMON_ENV_VAR,
    ]) {
      expect(seen).not.toHaveProperty(key);
    }
    expect(seen.PDO_SESSION_CAP).toBe("64");
    expect(seen.GIT_AUTHOR_NAME).toBe("PDO E2E");
    expect(seen.HOME).toBe(home);
  });

  it("refuses to start without the config's environment", () => {
    const { result, dump } = runWrapper(() => ({
      PATH: process.env.PATH ?? "/usr/bin",
      PDO_TOKEN: "fake-596",
    }));
    expect(result.status).toBe(2);
    expect(result.stderr).toContain(DAEMON_ENV_VAR);
    expect(fs.existsSync(dump)).toBe(false);
  });
});
