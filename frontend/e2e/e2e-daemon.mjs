#!/usr/bin/env node
// The e2e `webServer` (CORE-589): runs the daemon in a temporary home, never
// the real `~/.pdo`, and removes that home when the daemon stops.
//
//   node e2e-daemon.mjs <root> <home> [<from>=<to>…] -- <command…>
//
// 1. Wipes `<root>` (what an interrupted suite left), creates `<home>` in it,
//    and copies each `<from>` that exists to `<home>/<to>` (the real git
//    configuration: the daemon's commits need an identity).
// 2. Runs `<command…>` with the environment playwright.config computed
//    (`HOME=<home>` and no inherited node `PDO_*`, `e2eDaemonEnv`), passed as
//    JSON in `E2E_DAEMON_ENV` (CORE-596): Playwright merges its own
//    `process.env` under `webServer.env`, so the wrapper's own environment
//    still holds what the config dropped. Nothing of it reaches the daemon.
// 3. Forwards SIGTERM and SIGINT to it, then removes `<root>` once it exited.
//    A SIGKILL leaves `<root>`: the next start wipes it.

import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const argv = process.argv.slice(2);
const separator = argv.indexOf("--");
const [root, home, ...copies] = separator < 0 ? [] : argv.slice(0, separator);
const [command, ...args] = separator < 0 ? [] : argv.slice(separator + 1);
if (!root || !home || !command) {
  console.error("usage: e2e-daemon.mjs <root> <home> [<from>=<to>…] -- <command…>");
  process.exit(2);
}
// `DAEMON_ENV_VAR` of e2e-home.ts (a .ts this plain-node script cannot import).
const DAEMON_ENV_VAR = "E2E_DAEMON_ENV";
const daemonEnv = process.env[DAEMON_ENV_VAR];
if (!daemonEnv) {
  console.error(`e2e-daemon.mjs: ${DAEMON_ENV_VAR} is not set (playwright.config passes the daemon's environment in it)`);
  process.exit(2);
}
// Never wipe a folder that is not an e2e daemon's own.
if (!path.basename(root).startsWith("pdo-e2e-") || path.dirname(home) !== root) {
  console.error(`e2e-daemon.mjs: refusing ${root} (expected <tmp>/pdo-e2e-<port>, holding the home)`);
  process.exit(2);
}

fs.rmSync(root, { recursive: true, force: true });
fs.mkdirSync(home, { recursive: true });
for (const copy of copies) {
  const [from, to] = copy.split("=");
  if (!from || !to || !fs.existsSync(from)) continue;
  fs.mkdirSync(path.dirname(path.join(home, to)), { recursive: true });
  fs.copyFileSync(from, path.join(home, to));
}

const child = spawn(command, args, { stdio: "inherit", env: JSON.parse(daemonEnv) });

for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => {
    if (child.exitCode === null && child.signalCode === null) child.kill(signal);
  });
}

child.on("exit", (code, signal) => {
  fs.rmSync(root, { recursive: true, force: true });
  process.exit(code ?? (signal ? 1 : 0));
});
child.on("error", (error) => {
  console.error(`e2e-daemon.mjs: cannot start ${command}: ${error.message}`);
  fs.rmSync(root, { recursive: true, force: true });
  process.exit(1);
});
