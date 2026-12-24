#!/usr/bin/env node
// `make bench-gates REF="<ref> [<ref> …]"`: the dev loop measured, ref by ref, in
// a throwaway worktree (removed even on failure or Ctrl-C).
//
// Without PAIRS=: cold build, build with a warm sccache, time to the first
// structural failure (a 401-line file), the narrow check on a front-only diff, the
// full suite. A check missing at a ref is « n/a ». One column per ref.
//
// With PAIRS="<base>..<head>[..<fix>] | <file.patch> | <dir> …" (PAIRS=default: the
// four diffs of scripts/bench/diffs/): each diff applied on each ref of REF and
// measured at every verification level that ref has (lib/diffs.mjs): before the
// three levels, `make scoped` then `make gate` twice; after, UNIT, INTEGRATION,
// then FULL twice on the same SHA. Same warm-up on every ref, so the caches compare.
//
//   OUT=<file>        where the table goes (default target/bench-gates/bench-<date>.md)
//   MIN_FREE_GB=<n>   free disk needed before each measure (default 25)
//
// The output of every measure is kept in target/bench-gates/<ref>/<measure>.log.

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runBench } from "./lib/bench.mjs";
import { runDiffBench } from "./lib/diffbench.mjs";
import { applyLine, DEFAULT_DIFFS, parseDiffSpecs } from "./lib/diffs.mjs";
import { renderDiffTable } from "./lib/difftable.mjs";
import { createHost, isoNow, writeTable } from "./lib/host.mjs";
import { renderNotes, renderTable } from "./lib/table.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const outDir = path.join(root, "target/bench-gates");
const refs = (process.env.REF ?? "").split(/\s+/).filter(Boolean);
if (!refs.length) {
  console.error('bench-gates: REF="<ref> [<ref> …]" is required, e.g. make bench-gates REF="40e82f49 HEAD" [PAIRS=default]');
  process.exit(2);
}
const minFreeGb = Number(process.env.MIN_FREE_GB || 25);
const cachePort = String(4300 + Math.floor(Math.random() * 600));
const slug = (ref) => ref.replace(/[^A-Za-z0-9._-]+/g, "-");

let cacheDir = null;
const host = createHost({ root, name: "bench-gates", onSignal: async () => stopCache() });
const cacheEnv = () => ({ ...host.env, RUSTC_WRAPPER: "sccache", SCCACHE_DIR: cacheDir, SCCACHE_SERVER_PORT: cachePort });

function stopCache() {
  if (!cacheDir) return;
  host.tryRun("sccache", ["--stop-server"], cacheEnv());
  try {
    fs.rmSync(cacheDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  } catch (err) {
    console.error(`bench-gates: could not remove ${cacheDir}: ${err.message}; remove it by hand`);
  }
  cacheDir = null;
}

function cacheStats() {
  const stats = host.tryRun("sccache", ["--show-stats"], cacheEnv()) ?? "";
  host.tryRun("sccache", ["--zero-stats"], cacheEnv());
  const num = (name) => Number(new RegExp(`^${name}\\s+(\\d+)`, "m").exec(stats)?.[1] ?? NaN);
  const hits = num("Cache hits");
  const misses = num("Cache misses");
  return Number.isNaN(hits) ? "sccache stats unavailable" : `sccache ${hits} hits / ${misses} misses`;
}

/** The effects shared by both benches, the logs of `ref` in target/bench-gates/<ref>/. */
function commonOps(ref) {
  const logs = path.join(outDir, slug(ref));
  return {
    logs,
    now: isoNow,
    load: () => os.loadavg()[0],
    freeGb: () => host.freeGb(),
    readMakefile: (dir) => fs.readFileSync(path.join(dir, "Makefile"), "utf8"),
    addWorktree: async (r) => {
      fs.rmSync(logs, { recursive: true, force: true });
      fs.mkdirSync(logs, { recursive: true });
      return host.addWorktree(r);
    },
    removeWorktree: async (dir) => host.removeWorktree(dir),
    shell: async (dir, line) => (await host.bash(dir, line, host.env, path.join(logs, "setup.log"))).code,
  };
}

function opsFor(ref) {
  const common = commonOps(ref);
  return {
    ...common,
    sccache: () => host.tryRun("sccache", ["--version"]),
    startCache: async () => {
      cacheDir = fs.mkdtempSync(path.join(os.tmpdir(), "pdo-bench-sccache-"));
      host.tryRun("sccache", ["--start-server"], cacheEnv());
      host.tryRun("sccache", ["--zero-stats"], cacheEnv());
    },
    stopCache: async () => stopCache(),
    cacheStats,
    run: async (dir, m) => host.bash(dir, m.command, m.wrapped ? cacheEnv() : host.env, path.join(common.logs, `${m.id}.log`)),
  };
}

function diffOpsFor(ref) {
  const common = commonOps(ref);
  return {
    ...common,
    // A diff `<from>..<to>` is read from this repository; a patch file is read as is.
    applyPatch: async (dir, patch) => {
      const text = patch.kind === "range" ? `${host.git("diff", "--binary", patch.from, patch.to)}\n` : fs.readFileSync(path.resolve(root, patch.path), "utf8");
      const file = path.join(common.logs, "patch.diff");
      fs.writeFileSync(file, text);
      return common.shell(dir, applyLine(file));
    },
    run: async (dir, m) => host.bash(dir, m.command, host.env, path.join(common.logs, `${m.logId}.log`)),
  };
}

const machine = () => ({ cpus: os.cpus().length, os: `${os.type()} ${os.release()}`, sccache: host.tryRun("sccache", ["--version"]) });
const outFile = () => process.env.OUT || path.join(outDir, `bench-${new Date().toISOString().slice(0, 16).replace(/:/g, "")}.md`);

/** Runs `benchOne(ref)` on every ref, then writes the table `render(benches)`; true when a ref failed. */
async function benchEach(header, benchOne, render) {
  const benches = [];
  let failed = false;
  for (const ref of refs) {
    console.log(`==> bench-gates ${ref}${header}`);
    try {
      benches.push(await benchOne(ref));
    } catch (err) {
      failed = true;
      console.error(`bench-gates ${ref}: ${err.message} (worktree removed)`);
    }
  }
  if (benches.length) {
    const markdown = render(benches);
    console.log(`\n${markdown}\nTable written to ${writeTable(root, outFile(), markdown)}; logs in ${path.relative(root, outDir)}/`);
  }
  return failed;
}

const benchRefs = () =>
  benchEach("", (ref) => runBench(ref, { ops: opsFor(ref), minFreeGb }), (benches) => `${renderTable(benches)}\n\n${renderNotes(benches, machine())}\n`);

function benchDiffs(specs) {
  const listDir = (dir) => fs.readdirSync(path.resolve(root, dir)).filter((f) => f.endsWith(".patch")).sort().map((f) => path.join(dir, f));
  const isDir = (p) => fs.existsSync(path.resolve(root, p)) && fs.statSync(path.resolve(root, p)).isDirectory();
  const diffs = parseDiffSpecs(specs === "default" ? DEFAULT_DIFFS.join(" ") : specs, { isDir, listDir });
  const e2ePort = 5300 + Math.floor(Math.random() * 600);
  return benchEach(`: ${diffs.length} diff(s)`, (ref) => runDiffBench(ref, diffs, { ops: diffOpsFor(ref), minFreeGb, e2ePort }), (benches) => renderDiffTable(benches, machine()));
}

const pairs = (process.env.PAIRS ?? "").trim();
const failed = pairs ? await benchDiffs(pairs) : await benchRefs();
process.exit(failed ? 1 : 0);
