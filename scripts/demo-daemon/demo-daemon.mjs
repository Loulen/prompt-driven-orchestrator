// `make demo-daemon PORT=<p> [TEST_EXT=1] [DEFAULT_SOURCES=1] [DEMO_ENV='K=V …'] [BIND=<ip> | BIND_ALL=1]` and `make
// demo-daemon-stop PORT=<p> [KEEP=1]` (and `make demo-daemon-resync PORT=<p>`, the
// host's harness logins copied in again): a PDO daemon for an agentic test,
// sealed off from the user's (lib/daemon.mjs). See docs/agents/run-scenario.md.
//
//   node scripts/demo-daemon/demo-daemon.mjs start <port> [--test-ext] [--default-sources] [--env 'K=V …'] [--bind <ip>]
//   node scripts/demo-daemon/demo-daemon.mjs stop <port> [--keep]
//   node scripts/demo-daemon/demo-daemon.mjs resync <port>

import path from "node:path";
import { fileURLToPath } from "node:url";
import { resyncDemo, startDemo, stopDemo } from "./lib/daemon.mjs";
import { parsePort } from "./lib/env.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/** `--env 'A=1 B=2'` → { A: "1", B: "2" }. */
function parseExtra(text) {
  const extra = {};
  for (const pair of (text ?? "").split(/\s+/).filter(Boolean)) {
    const at = pair.indexOf("=");
    if (at <= 0) throw new Error(`DEMO_ENV: \`${pair}\` is not NAME=value`);
    extra[pair.slice(0, at)] = pair.slice(at + 1);
  }
  return extra;
}

async function main(argv) {
  const [verb, portText, ...rest] = argv;
  const flag = (name) => rest.includes(name);
  const value = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : undefined);
  if (verb === "start") {
    const port = parsePort(portText, process.env);
    const demo = await startDemo({ port, testExt: flag("--test-ext"), defaultSources: flag("--default-sources"), extra: parseExtra(value("--env")), bind: value("--bind"), repoRoot });
    const unset = Object.keys(process.env)
      .filter((key) => key.startsWith("PDO_"))
      .map((key) => `-u ${key} `)
      .join("");
    const extras = `${flag("--test-ext") ? ", with the test extension" : ""}${flag("--default-sources") ? ", with the default Sources" : ""}${value("--bind") ? `, listening on ${value("--bind")}` : ""}`;
    console.log(`demo daemon up on port ${port}${extras} (pid ${demo.pid}, HOME ${demo.paths.home}, log ${demo.paths.log})`);
    console.log(`PDO_DAEMON_URL=${demo.url}`);
    console.log(`PDO=${demo.pdo}`);
    console.log(`Drive it:  env ${unset}PDO_DAEMON_URL=${demo.url} ${demo.pdo} run list`);
    console.log(`Stop it:   make demo-daemon-stop PORT=${port}`);
  } else if (verb === "stop") {
    const port = parsePort(portText, process.env);
    stopDemo({ port, keep: flag("--keep") });
    console.log(`demo daemon of port ${port} stopped (tmux socket pdo-${port} killed)`);
  } else if (verb === "resync") {
    const port = parsePort(portText, process.env);
    const staged = resyncDemo({ port });
    console.log(`demo daemon of port ${port}: ${staged.length} auth files copied in again from ${process.env.HOME}`);
  } else {
    throw new Error("usage: demo-daemon.mjs start|stop|resync <port>");
  }
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`demo-daemon: ${error.message}`);
  process.exit(1);
});
