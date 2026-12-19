// Runs the steps of `make test` one after the other and stops at the first that
// fails (inside a step, the tool lists all its failures: nextest without fail-fast),
// then prints the duration of each step, the lines that name what failed, and ends
// on one stable verdict line: `GATE: OK` or `GATE: FAILED <step>`.

import { spawn } from "node:child_process";

const ANSI = /\u001b\[[0-9;]*[A-Za-z]/g;
// nextest/vitest `FAIL`, rustc/cargo `error:`/`error[E…]:`, vitest `×`, node --test `not ok`.
const FAILURE = /\bFAIL\b|^error(\[E\d+\])?:|^\s*[×✗]\s|^\s*not ok\b/;
const MAX_LINES = 20;
const TAIL = 5;

/** The lines of `output` that name a failure (at most 20), or its last lines when none does. */
export function failureLines(output) {
  const lines = output.replace(ANSI, "").split("\n").map((l) => l.replace(/\r$/, ""));
  const found = [...new Set(lines.filter((l) => FAILURE.test(l)))];
  if (!found.length) return lines.filter((l) => l.trim()).slice(-TAIL);
  if (found.length <= MAX_LINES) return found;
  return [...found.slice(0, MAX_LINES), `… (+${found.length - MAX_LINES} more)`];
}

/** The last line of a gate's log: `GATE: OK`, or `GATE: FAILED ` and the failed step names, once each, in run order. */
export function verdictLine(failedNames) {
  return failedNames.length ? `GATE: FAILED ${[...new Set(failedNames)].join(", ")}` : "GATE: OK";
}

/** The verdict line of a gate that could not run its steps: `GATE: ERROR ` and the first line of `message`. */
export function errorLine(message) {
  return `GATE: ERROR ${message.split("\n")[0]}`;
}

const seconds = (ms) => `${(ms / 1000).toFixed(1)} s`;

/** Runs `command` under bash from `cwd` with `env`, its output shown as it comes and kept. */
export function shellExec(cwd, env = process.env) {
  return (step) =>
    new Promise((resolve) => {
      const child = spawn("bash", ["-c", step.command], { cwd, env, stdio: ["ignore", "pipe", "pipe"] });
      let output = "";
      child.stdout.on("data", (chunk) => {
        process.stdout.write(chunk);
        output += chunk;
      });
      child.stderr.on("data", (chunk) => {
        process.stderr.write(chunk);
        output += chunk;
      });
      child.on("error", (err) => resolve({ code: 127, output: `${output}\nerror: ${err.message}` }));
      child.on("close", (code, signal) => resolve({ code: code ?? (signal ? 128 : 1), output }));
    });
}

/**
 * Runs `steps` (`{ name, command, reason? }`) in order with `exec`, up to the first
 * that fails; the steps after it are listed as not run, and `skipped` (`{ name }`, the
 * steps the memory of `make test` spares) as skipped. `onResult(step, code)` hears
 * each step that ran. Returns the exit code: 0 when every step passed, 1 otherwise.
 */
export async function runSteps(steps, { exec, log = console.log, now = Date.now, skipped = [], onResult = () => {} }) {
  let failure = null;
  const timings = [];
  const started = now();
  for (const [i, step] of steps.entries()) {
    const label = step.name === step.command ? step.command : `${step.name}: ${step.command}`;
    log(`\n==> [${i + 1}/${steps.length}] ${label}`);
    if (step.reason) log(`    why: ${step.reason}`);
    const t0 = now();
    const { code, output } = await exec(step);
    const took = now() - t0;
    timings.push({ step, took, code });
    onResult(step, code);
    if (code === 0) log(`<== ok ${step.name} in ${seconds(took)}`);
    else {
      log(`<== FAILED ${step.name} (exit ${code}) in ${seconds(took)}`);
      failure = { step, code, lines: failureLines(output) };
      break;
    }
  }
  const total = now() - started;
  log("\n==> Steps");
  for (const { step, took, code } of timings) log(`    ${(code === 0 ? "ok" : "FAILED").padEnd(7)} ${seconds(took).padStart(8)}  ${step.name}`);
  for (const step of steps.slice(timings.length)) log(`    ${"not run".padEnd(7)} ${"-".padStart(8)}  ${step.name}`);
  for (const step of skipped) log(`    ${"skipped".padEnd(7)} ${"-".padStart(8)}  ${step.name} (green on the last pass, untouched since)`);
  if (!failure) {
    if (!steps.length && skipped.length) log(`nothing to rerun: the ${skipped.length} steps were green on the last pass, untouched since`);
    else log(`all ${steps.length} steps passed in ${seconds(total)}${skipped.length ? `, ${skipped.length} skipped (green on the last pass)` : ""}`);
    log(verdictLine([]));
    return 0;
  }
  const notRun = steps.length - timings.length;
  log(`stopped at the first failure, ${timings.length} of ${steps.length} steps run (${seconds(total)})${notRun ? `, ${notRun} not run` : ""}:`);
  log(`\nFAILED ${failure.step.name} (exit ${failure.code}): ${failure.step.command}`);
  for (const line of failure.lines) log(`    ${line}`);
  log("");
  log(verdictLine([failure.step.name]));
  return 1;
}
