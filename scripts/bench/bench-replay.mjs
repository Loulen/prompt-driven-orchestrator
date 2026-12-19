#!/usr/bin/env node
// `make bench-replay RUN=<run-id>`: a real Run's implementer iterations replayed.
// Then: the `make scoped` passes of each iteration, read from the node's transcript
// on the daemon (read only: `GET /runs/<id>/refs`, `GET …/transcript`). Now: in one
// throwaway worktree (removed even on failure or Ctrl-C), warmed up once, each
// iteration's diff committed over the new `make test` (lib/replay.mjs › OVERLAY),
// then UNIT; INTEGRATION once on the ticket's final SHA.
//
//   URL=<daemon url>   else PDO_DAEMON_URL; PDO_TOKEN as the bearer when set
//   NODE=<node id>     the implementer (default: the node with the most iterations)
//   DRY_RUN=1          the passes of then only, nothing measured
//   OUT=<file>         where the table goes (default target/bench-gates/replay-<run>.md)
//   MIN_FREE_GB=<n>    free disk needed before each check (default 10)

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { WARM_UP } from "./lib/diffs.mjs";
import { createHost, writeTable } from "./lib/host.mjs";
import { checkPasses, diffArgs, iterationBase, iterations, OVERLAY, renderReplay, replayCommit, testLine } from "./lib/replay.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const runId = process.env.RUN;
const daemon = (process.env.URL || process.env.PDO_DAEMON_URL || "").replace(/\/+$/, "");
if (!runId || !daemon) {
  console.error("bench-replay: RUN=<run-id> is required, and URL=<daemon url> when PDO_DAEMON_URL is not set");
  process.exit(2);
}
const headers = process.env.PDO_TOKEN ? { Authorization: `Bearer ${process.env.PDO_TOKEN}` } : {};
const minFreeGb = Number(process.env.MIN_FREE_GB || 10);
const logs = path.join(root, "target/bench-gates", `replay-${runId}`);

async function get(route) {
  const res = await fetch(`${daemon}${route}`, { headers });
  if (!res.ok) throw new Error(`GET ${route}: HTTP ${res.status}`);
  return res.json();
}

/** Every entry of a node's transcript at one iteration, page after page. */
async function transcript(node, iter) {
  const entries = [];
  let after = 0;
  for (;;) {
    const page = await get(`/runs/${runId}/nodes/${node}/transcript?iter=${iter}&after=${after}`);
    entries.push(...(page.entries ?? []));
    if (page.next === undefined || page.next === null || page.next === after) return entries;
    after = page.next;
  }
}

const host = createHost({ root, name: "bench-replay" });
const log = (line) => console.log(line);

async function shell(dir, line, file = "setup") {
  const result = await host.bash(dir, line, host.env, path.join(logs, `${file}.log`));
  if (result.code !== 0) throw new Error(`${line.split("\n")[0]}: exit ${result.code} (log: ${path.relative(root, logs)}/${file}.log)`);
  return result;
}

/** The worktree at `base`, the new `make test` laid over it and committed, then the diff `base..to` committed: the commit to compare against. */
async function stage(dir, base, to, label) {
  await shell(dir, `git reset -q --hard ${base} && git clean -fdq && rm -rf target/make-test`);
  for (const p of OVERLAY) {
    fs.rmSync(path.join(dir, p), { recursive: true, force: true });
    fs.cpSync(path.join(root, p), path.join(dir, p), { recursive: true });
  }
  await shell(dir, replayCommit(`bench-replay: the new make test over ${base.slice(0, 10)}`));
  const overlay = host.git("-C", dir, "rev-parse", "HEAD");
  const patch = path.join(logs, "patch.diff");
  fs.writeFileSync(patch, `${host.git(...diffArgs(base, to))}\n`);
  await shell(dir, `git apply --index --allow-empty '${patch}' && ${replayCommit(`bench-replay: ${label}`)}`);
  return overlay;
}

async function measure(dir, level, base, logId) {
  const free = host.freeGb(dir);
  if (free < minFreeGb) return { skipped: `${free.toFixed(0)} GB free, ${minFreeGb} needed` };
  const line = testLine(level, base);
  log(`  ${logId}: ${line} (load ${os.loadavg()[0].toFixed(1)}) …`);
  const { code, seconds } = await host.bash(dir, line, host.env, path.join(logs, `${logId}.log`));
  const outcome = code === 0 ? "ok" : `failed (exit ${code})`;
  log(`  ${logId}: ${outcome} in ${Math.round(seconds)} s`);
  return { seconds, outcome };
}

/** The base of an iteration: since the integration branch it merged, else its start. */
function baseOf({ before, after }) {
  const merges = host
    .git("rev-list", "--merges", "--first-parent", `${before}..${after}`)
    .split("\n")
    .filter(Boolean)
    .map((sha) => ({ sha, secondParent: host.git("rev-parse", `${sha}^2`) }));
  return iterationBase({ before, merges });
}

async function main() {
  const iters = iterations((await get(`/runs/${runId}/refs`)).refs ?? [], process.env.NODE || undefined);
  if (!iters.length) throw new Error(`no implementer iteration in the refs of ${runId}`);
  const rows = [];
  for (const it of iters) {
    const passes = checkPasses(await transcript(it.node, it.iter));
    log(`iteration ${it.iter}: ${passes.length} pass(es) of make scoped, ${Math.round(passes.reduce((s, p) => s + p.seconds, 0) / 60)} min`);
    for (const p of passes) log(`  ${p.start} -> ${p.end} (${p.status}): ${p.command.split("\n")[0].slice(0, 120)}`);
    rows.push({ iter: it.iter, passes, before: it.before, after: it.after, base: baseOf(it) });
  }
  const machine = { cpus: os.cpus().length, os: `${os.type()} ${os.release()}` };
  let integration = null;
  if (process.env.DRY_RUN !== "1") {
    fs.rmSync(logs, { recursive: true, force: true });
    fs.mkdirSync(logs, { recursive: true });
    const { dir } = host.addWorktree(rows[0].base);
    try {
      for (const line of WARM_UP) {
        log(`  warm-up: ${line}`);
        await shell(dir, line, "warm-up");
      }
      for (const row of rows) {
        const overlay = await stage(dir, row.base, row.after, `iteration ${row.iter}`);
        row.unit = await measure(dir, "UNIT", overlay, `iter-${row.iter}-unit`);
      }
      const overlay = await stage(dir, rows[0].base, rows.at(-1).after, "the ticket");
      integration = await measure(dir, "INTEGRATION", overlay, "ticket-integration");
    } finally {
      host.removeWorktree(dir);
    }
  }
  const markdown = renderReplay({ runId, rows, integration, machine });
  const out = process.env.OUT || path.join("target/bench-gates", `replay-${runId}.md`);
  console.log(`\n${markdown}\nTable written to ${writeTable(root, out, markdown)}`);
}

main().catch((err) => {
  console.error(`bench-replay: ${err.message}`);
  process.exit(1);
});
