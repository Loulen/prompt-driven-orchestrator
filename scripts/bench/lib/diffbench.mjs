// One diff bench: a throwaway worktree at a ref, warmed up once, then each diff
// applied, committed and checked at every level the ref has (lib/diffs.mjs), the
// worktree reset between two diffs and removed whatever happens. Every effect goes
// through `ops`, so the sequence is tested without git, cargo or make.

import { hasLevels } from "./plan.mjs";
import { commitLine, diffSteps, levelChecks, resetLine, WARM_UP } from "./diffs.mjs";

/** `ok`, `failed (exit N)`, or for the change meant to fail, `failed as expected` / `not caught`. */
export function checkOutcome(row, code) {
  if (row === "prior") return code === 0 ? "not caught" : "failed as expected";
  return code === 0 ? "ok" : `failed (exit ${code})`;
}

/**
 * Runs the diffs on `ref`. `ops`:
 * - `addWorktree(ref)` -> `{ dir, sha }`, `removeWorktree(dir)`, `readMakefile(dir)`;
 * - `shell(dir, line)` -> exit code (warm-up, reset, commit: not timed);
 * - `applyPatch(dir, patch)` -> exit code;
 * - `run(dir, { command, logId })` -> `{ code, seconds }`;
 * - `freeGb()`, `load()`, `now()`.
 * A diff whose patch does not apply is reported and skipped; below `minFreeGb`, the
 * checks left are skipped, never run on a full disk.
 */
export async function runDiffBench(ref, diffs, { ops, minFreeGb = 25, e2ePort = 5273, log = console.log }) {
  const startedAt = ops.now();
  const loadStart = ops.load();
  const { dir, sha } = await ops.addWorktree(ref);
  try {
    const levels = hasLevels(ops.readMakefile(dir));
    const checks = levelChecks({ levels, base: sha, e2ePort });
    const warmStart = Date.now();
    for (const line of WARM_UP) {
      log(`  warm-up: ${line}`);
      if ((await ops.shell(dir, line)) !== 0) throw new Error(`warm-up failed: ${line}`);
    }
    const warmUpSeconds = (Date.now() - warmStart) / 1000;
    const results = [];
    let stop = null;
    for (const diff of diffs) {
      const measures = [];
      results.push({ name: diff.name, measures });
      if ((await ops.shell(dir, resetLine(sha))) !== 0) throw new Error(`could not reset the worktree to ${sha}`);
      for (const step of diffSteps(diff, checks)) {
        if (step.apply) {
          if ((await ops.applyPatch(dir, step.apply)) !== 0 || (await ops.shell(dir, commitLine(step.message))) !== 0) {
            measures.push({ row: "narrow", skipped: "the patch does not apply at this ref" });
            log(`  ${diff.name}: the patch does not apply`);
            break;
          }
          continue;
        }
        const { row, command } = step.measure;
        const free = ops.freeGb();
        if (!stop && free < minFreeGb) stop = `${free.toFixed(0)} GB free, ${minFreeGb} needed`;
        if (stop) {
          measures.push({ row, skipped: stop });
          continue;
        }
        const load = ops.load();
        log(`  ${diff.name} / ${row}: ${command} (load ${load.toFixed(1)}) …`);
        const { code, seconds } = await ops.run(dir, { command, logId: `${diff.name}-${row}` });
        const result = { row, command, seconds, load, code, outcome: checkOutcome(row, code) };
        measures.push(result);
        log(`  ${diff.name} / ${row}: ${result.outcome} in ${Math.round(seconds)} s`);
      }
    }
    return { ref, sha, levels, warmUpSeconds, diffs: results, startedAt, finishedAt: ops.now(), loadStart, loadEnd: ops.load() };
  } finally {
    await ops.removeWorktree(dir);
  }
}
