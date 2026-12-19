#!/usr/bin/env node
// `make test SCOPE=UNIT|INTEGRATION|FULL` (UNIT by default): the checks of the diff at
// that level, from the cheapest to the most expensive, stopping at the first failure.
//
//   SCOPE=<level>  UNIT (default), INTEGRATION or FULL (lib/plan.mjs)
//   BASE=<ref>     diff against the merge-base with <ref>; else the branch the Run
//                  started from (PDO_SOURCE_BRANCH, handed in as TEST_SOURCE_BRANCH by
//                  the Makefile), else the nearest local branch this one started from
//   DRY_RUN=1      print the plan, run nothing, remember nothing
//   FRESH=1        forget the memory: a complete pass (it is then remembered)
//
// The diff is the working tree (committed or not, untracked files included) against
// the merge-base. The plan is printed, step by step with its reason, then run; the
// durations of the steps close the log, then the verdict: `GATE: OK`,
// `GATE: FAILED <step>` (exit 1), or `GATE: ERROR <message>` when it could not run
// (exit 2); DRY_RUN=1 runs nothing, so gives none. Through `make test`, make turns any
// non-zero exit into its own 2: read the `GATE:` line to tell a red step from an error.
//
// The memory (lib/memory.mjs, kept in target/make-test/ by lib/state.mjs): UNIT reruns
// the steps that failed or did not run on its last pass, plus those the delta since
// touches; INTEGRATION and FULL answer `GATE: OK` at once on a commit already green at
// that level or above, with a clean tree and the same toolchain, and remember a green
// pass only on a clean tree.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ciRunSteps } from "./lib/ci.mjs";
import { listed } from "./lib/commands.mjs";
import { CONTRACT_PATHS } from "./lib/contract.mjs";
import { buildEnv } from "./lib/env.mjs";
import { chooseBase, pickBase, planTest } from "./lib/plan.mjs";
import { alreadyGreen, completeReason, incrementalSteps, recordGreen, unitPass } from "./lib/memory.mjs";
import { errorLine, runSteps, shellExec, verdictLine } from "./lib/run.mjs";
import { dirtyFiles, headSha, isAncestor, loadState, saveState, snapshotTree, toolchain, treeDelta } from "./lib/state.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const CI = ".github/workflows/ci.yml";
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }).trim();
const tryGit = (...args) => {
  try {
    return execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return null;
  }
};
const lines = (text) => (text ? text.split("\n").filter(Boolean) : []);

/** The nearest local branch this one started from (lib/plan.mjs › pickBase). */
function nearestBranch() {
  const current = tryGit("symbolic-ref", "--quiet", "--short", "HEAD");
  const candidates = lines(git("for-each-ref", "--format=%(refname:short) %(ahead-behind:HEAD)", "refs/heads"))
    .map((line) => line.split(" "))
    .filter(([ref]) => ref !== current)
    .map(([ref, ahead, behind]) => ({ ref, ahead: Number(ahead), behind: Number(behind) }));
  return pickBase(candidates);
}

/** `{ name, dir, deps, lib }` of every workspace member, from `cargo metadata` (compiles nothing). */
function workspaceCrates() {
  const meta = JSON.parse(
    execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }),
  );
  const names = new Set(meta.packages.map((p) => p.name));
  return meta.packages.map((p) => ({
    name: p.name,
    dir: path.relative(root, path.dirname(p.manifest_path)),
    deps: [...new Set(p.dependencies.map((d) => d.name).filter((n) => names.has(n)))],
    lib: p.targets.some((t) => t.kind.some((k) => k === "lib" || k === "proc-macro")),
  }));
}

function rustFiles(dir) {
  return fs.readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((e) => e.isFile() && e.name.endsWith(".rs"))
    .map((e) => path.join(e.parentPath ?? e.path, e.name));
}

/** `{ path: [crate…] }`: the files outside a crate's folder that its sources `include_str!`/`include_bytes!`. */
function embeddedFiles(crates) {
  const embeds = {};
  const INCLUDE = /include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)/g;
  for (const crate of crates) {
    for (const file of rustFiles(path.join(root, crate.dir))) {
      for (const [, literal] of fs.readFileSync(file, "utf8").matchAll(INCLUDE)) {
        const target = path.relative(root, path.resolve(path.dirname(file), literal));
        if (target.startsWith(`${crate.dir}/`) || target.startsWith("..")) continue;
        embeds[target] = [...new Set([...(embeds[target] ?? []), crate.name])];
      }
    }
  }
  return embeds;
}

// A Rust type the front sees is a ts-rs one: `#[derive(… TS …)]` or a `#[ts(…)]` attribute.
const DECLARES_TS = /#\[ts\(|derive\([^)]*\bTS\b/;

/** The changed `.rs` files declaring a TS type, before (at `base`) or after the change. */
function typeFiles(changed, base) {
  return changed.filter((file) => {
    if (!file.endsWith(".rs")) return false;
    const now = path.join(root, file);
    if (fs.existsSync(now) && DECLARES_TS.test(fs.readFileSync(now, "utf8"))) return true;
    return DECLARES_TS.test(tryGit("show", `${base}:${file}`) ?? "");
  });
}

function scriptSuites() {
  return fs.readdirSync(path.join(root, "scripts"), { withFileTypes: true })
    .filter((e) => e.isDirectory() && fs.existsSync(path.join(root, "scripts", e.name, "test")))
    .map((e) => `scripts/${e.name}`);
}

/** The plan of `changed` at `level`, from what the repository says. */
function planner(level, mergeBase) {
  const crates = workspaceCrates();
  const embeds = embeddedFiles(crates);
  const suites = scriptSuites();
  const ciSteps = level === "FULL" ? ciRunSteps(fs.readFileSync(path.join(root, CI), "utf8")) : [];
  return (changed) =>
    planTest({
      level,
      changed,
      crates,
      embeds,
      typeFiles: typeFiles(changed, mergeBase),
      scriptSuites: suites,
      contractPaths: [...CONTRACT_PATHS],
      contractCheck: `node scripts/gates/contract.mjs ${mergeBase}`,
      ciSteps,
      frontendInstalled: fs.existsSync(path.join(root, "frontend/node_modules")),
      existing: (file) => fs.existsSync(path.join(root, file)),
    });
}

/**
 * UNIT's incremental pass (lib/memory.mjs): `{ steps, skipped, why, remember }`, the
 * steps to run, those the last pass spares, why, and how to record this pass.
 */
function unitMemory({ plan, planOf, mergeBase, tools, fresh, last }) {
  const tree = snapshotTree(root);
  const delta = last && !fresh ? treeDelta(root, last.tree, tree) : null;
  const baseKept = Boolean(last) && isAncestor(root, last.mergeBase, mergeBase);
  const complete = completeReason({ last, fresh, toolchain: tools, baseKept, deltaKnown: delta !== null });
  const remember = (skipped, results) =>
    saveState(root, (state) => ({ ...state, unit: unitPass({ tree, toolchain: tools, mergeBase, plan, skipped, results }) }));
  if (complete) return { steps: plan.steps, skipped: [], why: complete, remember };
  const { steps, skipped } = incrementalSteps({ plan, deltaPlan: delta.length ? planOf(delta) : null, last });
  const changed = delta.length ? `${delta.length} file(s) changed since the last pass: ${listed(delta, 10)}` : "nothing changed since the last pass";
  return { steps, skipped, why: `incremental (FRESH=1 for a complete pass): ${changed}`, remember };
}

async function main() {
  const level = (process.env.SCOPE || "UNIT").toUpperCase();
  const fresh = process.env.FRESH === "1";
  const dryRun = process.env.DRY_RUN === "1";
  const base = chooseBase({
    base: process.env.BASE,
    sourceBranch: process.env.TEST_SOURCE_BRANCH,
    refExists: (ref) => tryGit("rev-parse", "--verify", "--quiet", `${ref}^{commit}`) !== null,
    nearest: nearestBranch,
  });
  const mergeBase = git("merge-base", "HEAD", base.ref);
  const changed = [
    ...new Set([
      ...lines(git("diff", "--name-only", "--no-renames", mergeBase)),
      ...lines(git("ls-files", "--others", "--exclude-standard")),
    ]),
  ];
  console.log(`\n==> make test SCOPE=${level}: ${changed.length} changed file(s) since ${base.ref} (merge-base ${mergeBase.slice(0, 10)}), ${base.why}`);

  const tools = toolchain(root);
  const sha = headSha(root);
  const dirty = dirtyFiles(root);
  const state = loadState(root);
  // A pass checked the diff since its merge-base: it holds for the same one only.
  const memory = fresh
    ? { green: null, why: "FRESH=1: a complete pass" }
    : alreadyGreen({ level, sha, dirty, toolchain: tools, greens: state.greens, covers: (recorded) => recorded === mergeBase });
  if (memory.green) {
    console.log(`    ${memory.why}`);
    console.log(verdictLine([]));
    return 0;
  }

  const planOf = planner(level, mergeBase);
  const plan = planOf(changed);
  if (plan.docs.length) console.log(`    doc only, the structural checks cover it: ${listed(plan.docs, 10)}`);
  if (plan.uncovered.length) console.log(`    no step at this level (SCOPE=FULL covers them): ${listed(plan.uncovered, 10)}`);
  const unit = level === "UNIT" ? unitMemory({ plan, planOf, mergeBase, tools, fresh, last: state.unit }) : null;
  const steps = unit?.steps ?? plan.steps;
  const skipped = unit?.skipped ?? [];
  console.log(`    memory: ${unit?.why ?? memory.why}`);
  console.log("    plan, stopping at the first failure:");
  for (const step of steps) {
    console.log(`      - ${step.name === step.command ? step.command : `${step.name}: ${step.command}`}\n          why: ${step.reason}`);
  }
  for (const step of skipped) console.log(`      - skipped ${step.name}: ${step.reason}`);
  const { env, note } = buildEnv(level, { steps }, process.env);
  delete env.TEST_SOURCE_BRANCH;
  if (note) console.log(note);
  if (dryRun) return 0;

  const results = new Map();
  const code = await runSteps(steps, { exec: shellExec(root, env), skipped, onResult: (step, c) => results.set(step.name, c) });
  if (unit) unit.remember(skipped, results);
  else if (code === 0) rememberGreen({ level, sha, mergeBase, dirty, tools });
  return code;
}

/** Records `sha` green at `level` when the tree was clean before the pass and still is, on the same commit. */
function rememberGreen({ level, sha, mergeBase, dirty, tools }) {
  if (dirty.length || dirtyFiles(root).length || headSha(root) !== sha) {
    console.log(`(not remembered: the tree was not clean, or the commit moved, during the pass)`);
    return;
  }
  const entry = { sha, level, mergeBase, toolchain: tools, at: new Date().toISOString().slice(0, 16).replace("T", " ") };
  saveState(root, (state) => ({ ...state, greens: recordGreen(state.greens, entry) }));
  console.log(`(remembered: ${sha.slice(0, 10)} green at SCOPE=${level}; the next SCOPE=${level} on it answers at once)`);
}

main().then(
  (code) => process.exit(code),
  (err) => {
    console.error(`make test: ${err.message}`);
    console.log(errorLine(err.message));
    process.exit(2);
  },
);
