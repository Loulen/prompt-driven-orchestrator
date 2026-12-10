#!/usr/bin/env node
// `make stress`: the tests FILTER selects, run RUNS times on a loaded machine,
// then how many runs each test failed (or leaked) in. A test that passes alone
// and fails under load shows here before it reaches a gate.
//
//   FILTER=<filterset>  nextest's -E filterset (required), e.g. 'test(/provided_runner/)'
//   RUNS=3              how many runs
//   LOAD=<n>            busy loops on the CPU during each run (default: the CPUs)
//   THREADS=<n>         nextest's --test-threads (default: twice the CPUs)
//
// The tests are built once, before any load. The whole output of each run is
// kept in target/stress/run-<i>.log (the panics). Exit 0 when no test failed,
// 1 when one did, 2 when a run said nothing usable (no test selected, a build
// or setup error): never a green answer for tests that did not run.

import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { outcomes, report, summary, tally } from "./lib/tally.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const cpus = os.availableParallelism();
const number = (name, fallback) => {
  const value = Number.parseInt(process.env[name] ?? "", 10);
  return Number.isFinite(value) && value >= 0 ? value : fallback;
};

// The busy loops of the run in progress: stopped whatever ends this process.
const burners = new Set();
const stopBurners = () => {
  for (const burner of burners) burner.kill("SIGKILL");
  burners.clear();
};
process.on("exit", stopBurners);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(signal, () => {
    stopBurners();
    process.exit(130);
  });
}
// Each loop also stops by itself once this process is gone (a SIGKILL).
const BUSY_LOOP = "const p = process.ppid; for (let i = 0; ; i++) if ((i & 0xffffff) === 0 && process.ppid !== p) process.exit();";

/** One nextest run beside `load` busy loops: `{ code, output }`. */
function loadedRun(i, { nextest, runs, load, threads, logs }) {
  for (let n = 0; n < load; n += 1) {
    burners.add(spawn(process.execPath, ["-e", BUSY_LOOP], { stdio: "ignore" }));
  }
  console.log(`\n==> run ${i}/${runs}: ${threads} test threads, ${load} busy loop(s)`);
  return new Promise((resolve) => {
    const child = spawn("cargo", [...nextest, "--no-fail-fast", "--test-threads", String(threads)], {
      cwd: root,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let output = "";
    let partial = "";
    const keep = (chunk) => {
      output += chunk;
      const lines = (partial + chunk).split("\n");
      partial = lines.pop();
      for (const line of lines) {
        if (/\b(FAIL|LEAK|TIMEOUT|SIG[A-Z]+)\b|Summary/.test(line)) console.log(line);
      }
    };
    child.stdout.on("data", keep);
    child.stderr.on("data", keep);
    const done = (code) => {
      stopBurners();
      const log = path.join(logs, `run-${i}.log`);
      fs.writeFileSync(log, output);
      console.log(`    whole output: ${path.relative(root, log)}`);
      resolve({ code, output });
    };
    child.on("error", (err) => done(`spawn: ${err.message}`));
    child.on("close", (code, signal) => done(code ?? signal));
  });
}

async function main() {
  const filter = process.env.FILTER;
  if (!filter) {
    throw new Error("FILTER=<nextest filterset> is required, e.g. FILTER='test(/provided_runner/)'");
  }
  const runs = Math.max(1, number("RUNS", 3));
  const load = number("LOAD", cpus);
  const threads = Math.max(1, number("THREADS", cpus * 2));
  const logs = path.join(root, "target", "stress");
  fs.mkdirSync(logs, { recursive: true });
  const nextest = ["nextest", "run", "--workspace", "-E", filter];

  console.log(`==> build: cargo ${nextest.join(" ")} --no-run`);
  execFileSync("cargo", [...nextest, "--no-run"], { cwd: root, stdio: "inherit" });

  const seen = [];
  for (let i = 1; i <= runs; i += 1) {
    const { code, output } = await loadedRun(i, { nextest, runs, load, threads, logs });
    const ran = summary(output);
    const run = outcomes(output);
    // A run that failed without naming a failed test, or that ran none, told nothing.
    if (!ran || ran.run === 0 || (code !== 0 && run.failed.size === 0)) {
      throw new Error(
        `run ${i} ran no test or stopped before its tests (exit ${code}): see target/stress/run-${i}.log`,
      );
    }
    console.log(`    ${ran.run} test(s) run`);
    seen.push(run);
  }
  const rows = tally(seen);
  console.log(`\n${report(rows, runs)}`);
  return rows.some((r) => r.failed > 0) ? 1 : 0;
}

main().then(
  (code) => process.exit(code),
  (err) => {
    console.error(`stress: ${err.message}`);
    process.exit(2);
  },
);
