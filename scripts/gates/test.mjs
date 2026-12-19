#!/usr/bin/env node
// `make test SCOPE=UNIT|INTEGRATION|FULL` (UNIT by default): the checks of the diff at
// that level, from the cheapest to the most expensive, stopping at the first failure.
//
//   SCOPE=<level>  UNIT (default), INTEGRATION or FULL (lib/plan.mjs)
//   BASE=<ref>     diff against the merge-base with <ref>; else the branch the Run
//                  started from (PDO_SOURCE_BRANCH, handed in as TEST_SOURCE_BRANCH by
//                  the Makefile), else the nearest local branch this one started from
//   DRY_RUN=1      print the plan, run nothing
//
// The diff is the working tree (committed or not, untracked files included) against
// the merge-base. The plan is printed, step by step with its reason, then run; the
// durations of the steps close the log, then the verdict: `GATE: OK`,
// `GATE: FAILED <step>` (exit 1), or `GATE: ERROR <message>` when it could not run
// (exit 2); DRY_RUN=1 runs nothing, so gives none. Through `make test`, make turns any
// non-zero exit into its own 2: read the `GATE:` line to tell a red step from an error.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ciRunSteps } from "./lib/ci.mjs";
import { listed } from "./lib/commands.mjs";
import { CONTRACT_PATHS } from "./lib/contract.mjs";
import { buildEnv } from "./lib/env.mjs";
import { chooseBase, pickBase, planTest } from "./lib/plan.mjs";
import { errorLine, runSteps, shellExec } from "./lib/run.mjs";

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

async function main() {
  const level = (process.env.SCOPE || "UNIT").toUpperCase();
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
  const crates = workspaceCrates();
  const plan = planTest({
    level,
    changed,
    crates,
    embeds: embeddedFiles(crates),
    typeFiles: typeFiles(changed, mergeBase),
    scriptSuites: scriptSuites(),
    contractPaths: [...CONTRACT_PATHS],
    contractCheck: `node scripts/gates/contract.mjs ${mergeBase}`,
    ciSteps: level === "FULL" ? ciRunSteps(fs.readFileSync(path.join(root, CI), "utf8")) : [],
    frontendInstalled: fs.existsSync(path.join(root, "frontend/node_modules")),
    existing: (file) => fs.existsSync(path.join(root, file)),
  });

  console.log(`\n==> make test SCOPE=${level}: ${changed.length} changed file(s) since ${base.ref} (merge-base ${mergeBase.slice(0, 10)}), ${base.why}`);
  if (plan.docs.length) console.log(`    doc only, the structural checks cover it: ${listed(plan.docs, 10)}`);
  if (plan.uncovered.length) console.log(`    no step at this level (SCOPE=FULL covers them): ${listed(plan.uncovered, 10)}`);
  console.log("    plan, stopping at the first failure:");
  for (const step of plan.steps) {
    console.log(`      - ${step.name === step.command ? step.command : `${step.name}: ${step.command}`}\n          why: ${step.reason}`);
  }
  const { env, note } = buildEnv(level, plan, process.env);
  delete env.TEST_SOURCE_BRANCH;
  if (note) console.log(note);
  if (process.env.DRY_RUN === "1") return 0;
  return runSteps(plan.steps, { exec: shellExec(root, env) });
}

main().then(
  (code) => process.exit(code),
  (err) => {
    console.error(`make test: ${err.message}`);
    console.log(errorLine(err.message));
    process.exit(2);
  },
);
