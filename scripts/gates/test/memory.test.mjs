import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { alreadyGreen, completeReason, incrementalSteps, recordGreen, unitPass } from "../lib/memory.mjs";
import { planTest } from "../lib/plan.mjs";
import { dirtyFiles, headSha, isAncestor, loadState, saveState, snapshotTree, statePath, treeDelta } from "../lib/state.mjs";

const SHA = "a".repeat(40);
const TOOLS = "rustc 1.90.0 (abc), node v22";
const green = (level, extra = {}) => ({ sha: SHA, level, toolchain: TOOLS, at: "2026-12-19 10:00", ...extra });
const CRATES = [
  { name: "pdo-kernel", dir: "crates/pdo-kernel", deps: [], lib: true },
  { name: "pdo-run", dir: "crates/pdo-run", deps: ["pdo-kernel"], lib: true },
];
const unitPlan = (changed) => planTest({ level: "UNIT", changed, crates: CRATES });

test("a SHA green at the level, clean tree, same toolchain: already green, nothing to run", () => {
  const { green: found, why } = alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: [], toolchain: TOOLS, greens: [green("INTEGRATION")] });
  assert.equal(found.level, "INTEGRATION");
  assert.match(why, /^already green on aaaaaaaaaa \(SCOPE=INTEGRATION/);
});

test("a higher level counts for a lower one, never the reverse", () => {
  const greens = [green("FULL")];
  assert.equal(alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: [], toolchain: TOOLS, greens }).green.level, "FULL");
  assert.equal(alreadyGreen({ level: "UNIT", sha: SHA, dirty: [], toolchain: TOOLS, greens }).green.level, "FULL");
  const lower = alreadyGreen({ level: "FULL", sha: SHA, dirty: [], toolchain: TOOLS, greens: [green("INTEGRATION")] });
  assert.equal(lower.green, null);
  assert.match(lower.why, /no green pass recorded on aaaaaaaaaa at SCOPE=FULL/);
});

test("a SHA green against another merge-base does not count: its diff was another", () => {
  const greens = [green("INTEGRATION", { mergeBase: "b1" })];
  const covers = (base) => base === "b2";
  const other = alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: [], toolchain: TOOLS, greens, covers });
  assert.equal(other.green, null);
  assert.match(other.why, /another merge-base/);
  assert.equal(alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: [], toolchain: TOOLS, greens, covers: (b) => b === "b1" }).green.mergeBase, "b1");
});

test("a dirty tree, another SHA or another toolchain: the pass runs, and the output says why", () => {
  const greens = [green("FULL")];
  const dirty = alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: ["a.rs", "b.rs", "c.rs", "d.rs"], toolchain: TOOLS, greens });
  assert.equal(dirty.green, null);
  assert.match(dirty.why, /not clean \(a\.rs, b\.rs, c\.rs \(\+1 more\)\)/);
  assert.equal(alreadyGreen({ level: "INTEGRATION", sha: "b".repeat(40), dirty: [], toolchain: TOOLS, greens }).green, null);
  const tools = alreadyGreen({ level: "INTEGRATION", sha: SHA, dirty: [], toolchain: "rustc 1.91.0", greens });
  assert.equal(tools.green, null);
  assert.match(tools.why, /another toolchain/);
});

test("recording a green SHA replaces its twin and keeps the last 20", () => {
  let greens = [];
  for (let i = 0; i < 25; i++) greens = recordGreen(greens, green("INTEGRATION", { sha: String(i).padStart(40, "0") }));
  assert.equal(greens.length, 20);
  assert.equal(greens[0].sha, "5".padStart(40, "0"));
  const again = recordGreen([green("INTEGRATION"), green("FULL")], green("INTEGRATION", { at: "later" }));
  assert.deepEqual(again.map((g) => [g.level, g.at]), [["FULL", "2026-12-19 10:00"], ["INTEGRATION", "later"]]);
});

test("a complete UNIT pass: forced, first, another toolchain, a base moved back, a tree gone", () => {
  const last = { tree: "t", toolchain: TOOLS, mergeBase: SHA, steps: [] };
  const ok = { last, fresh: false, toolchain: TOOLS, baseKept: true, deltaKnown: true };
  assert.equal(completeReason(ok), null);
  assert.match(completeReason({ ...ok, fresh: true }), /FRESH=1/);
  assert.match(completeReason({ ...ok, last: null }), /no UNIT pass remembered/);
  assert.match(completeReason({ ...ok, toolchain: "other" }), /toolchain changed/);
  assert.match(completeReason({ ...ok, baseKept: false }), /merge-base moved back/);
  assert.match(completeReason({ ...ok, deltaKnown: false }), /gone from git/);
});

test("incremental UNIT: the failed step reruns, the green ones untouched since are skipped", () => {
  const plan = unitPlan(["crates/pdo-kernel/src/a.rs", "crates/pdo-run/src/b.rs"]);
  const last = unitPass({
    tree: "t",
    toolchain: TOOLS,
    mergeBase: SHA,
    plan,
    skipped: [],
    results: new Map([["fmt", 0], ["tidy", 0], ["nextest", 100]]),
  });
  assert.deepEqual(last.steps.map((s) => s.verdict), ["ok", "ok", "failed"]);
  // Nothing changed since: only the failed step.
  const same = incrementalSteps({ plan, deltaPlan: null, last });
  assert.deepEqual(same.steps.map((s) => s.name), ["nextest"]);
  assert.match(same.steps[0].reason, /^failed on the last pass/);
  assert.equal(same.steps[0].command, plan.steps[2].command);
  assert.deepEqual(same.skipped.map((s) => s.name), ["fmt", "tidy"]);
});

test("incremental UNIT: a step the delta touches reruns whole, the crates depending on the delta's included", () => {
  // pdo-run depends on pdo-kernel: a change to the kernel can break pdo-run's tests.
  const plan = unitPlan(["crates/pdo-kernel/src/a.rs", "crates/pdo-run/src/b.rs"]);
  const last = { tree: "t", toolchain: TOOLS, mergeBase: SHA, steps: plan.steps.map((s) => ({ name: s.name, command: s.command, verdict: "ok" })) };
  const delta = unitPlan(["crates/pdo-kernel/src/a.rs"]);
  const { steps, skipped } = incrementalSteps({ plan, deltaPlan: delta, last });
  assert.deepEqual(steps.map((s) => s.name), ["fmt", "tidy", "nextest"]);
  assert.equal(steps[2].command, "cargo nextest run -p pdo-kernel -p pdo-run --no-fail-fast");
  assert.match(steps[2].reason, /^changed since the last pass: touched: pdo-kernel/);
  assert.deepEqual(skipped, []);
});

test("incremental UNIT: a step the delta leaves alone is skipped; the contract check, which reads the commits, reruns on any delta", () => {
  const withContract = planTest({ level: "UNIT", changed: ["crates/pdo-run/src/b.rs", "frontend/src/a.ts"], crates: CRATES, contractPaths: ["frontend/src/"], contractCheck: "node contract.mjs" });
  const last = { steps: withContract.steps.map((s) => ({ name: s.name, verdict: "ok" })) };
  const { steps, skipped } = incrementalSteps({ plan: withContract, deltaPlan: unitPlan(["crates/pdo-run/src/b.rs"]), last });
  assert.deepEqual(steps.map((s) => s.name), ["fmt", "tidy", "contract", "nextest"]);
  assert.deepEqual(skipped.map((s) => s.name), ["typecheck", "lint", "vitest"]);
  // No delta at all: nothing reruns, the contract check included.
  assert.deepEqual(incrementalSteps({ plan: withContract, deltaPlan: null, last }).steps, []);
});

test("incremental UNIT: a step not run on the last pass (stopped before it) or new in the plan runs", () => {
  const plan = { steps: [{ name: "fmt", command: "f", reason: "r" }, { name: "vitest", command: "v", reason: "r" }, { name: "nextest", command: "n", reason: "r" }] };
  const last = { steps: [{ name: "fmt", verdict: "failed" }, { name: "vitest", verdict: "not run" }] };
  const { steps } = incrementalSteps({ plan, deltaPlan: null, last });
  assert.deepEqual(steps.map((s) => s.reason.split(";")[0]), ["failed on the last pass", "not run on the last pass (stopped before it)", "new in the plan since the last pass"]);
});

test("the pass remembered: ran steps by exit code, skipped ones stay green, the rest not run", () => {
  const plan = { steps: ["fmt", "tidy", "vitest", "nextest"].map((name) => ({ name, command: name })) };
  const pass = unitPass({ tree: "t", toolchain: TOOLS, mergeBase: SHA, plan, skipped: [{ name: "fmt" }], results: new Map([["tidy", 0], ["vitest", 1]]) });
  assert.deepEqual(pass.steps.map((s) => [s.name, s.verdict]), [["fmt", "ok"], ["tidy", "ok"], ["vitest", "failed"], ["nextest", "not run"]]);
});

// The repository side, on a throwaway git repository.
function fixture(t) {
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), "make-test-memory-"));
  t.after(() => fs.rmSync(repo, { recursive: true, force: true }));
  const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: repo, encoding: "utf8" }).trim();
  const write = (rel, text) => {
    fs.mkdirSync(path.dirname(path.join(repo, rel)), { recursive: true });
    fs.writeFileSync(path.join(repo, rel), text);
  };
  write(".gitignore", "target/\n");
  write("crates/pdo-kernel/src/a.rs", "pub fn a() {}\n");
  write("crates/pdo-run/src/b.rs", "pub fn b() {}\n");
  git("init", "-q", "-b", "main");
  git("add", ".");
  git("commit", "-qm", "base");
  return { repo, git, write };
}

test("fixture: the tree id follows the files on disk, untracked included, ignored excluded, the index untouched", (t) => {
  const { repo, git, write } = fixture(t);
  const clean = snapshotTree(repo);
  assert.equal(clean, git("rev-parse", "HEAD^{tree}"));
  write("target/out.bin", "ignored");
  assert.equal(snapshotTree(repo), clean);
  write("crates/pdo-run/src/b.rs", "pub fn b() { broken }\n");
  write("crates/pdo-run/src/new.rs", "pub fn n() {}\n");
  const edited = snapshotTree(repo);
  assert.notEqual(edited, clean);
  assert.deepEqual(treeDelta(repo, clean, edited), ["crates/pdo-run/src/b.rs", "crates/pdo-run/src/new.rs"]);
  assert.equal(git("status", "--porcelain"), "M crates/pdo-run/src/b.rs\n?? crates/pdo-run/src/new.rs");
  assert.equal(treeDelta(repo, "f".repeat(40), edited), null);
});

test("fixture: relance incrémentale, a one-line fix after a failure reruns the failed step and the delta's", (t) => {
  const { repo, write } = fixture(t);
  write("crates/pdo-run/src/b.rs", "pub fn b() { broken }\n");
  const first = snapshotTree(repo);
  const plan = unitPlan(["crates/pdo-run/src/b.rs"]);
  saveState(repo, (s) => ({ ...s, unit: unitPass({ tree: first, toolchain: TOOLS, mergeBase: SHA, plan, skipped: [], results: new Map([["fmt", 0], ["tidy", 0], ["nextest", 100]]) }) }));
  write("crates/pdo-run/src/b.rs", "pub fn b() {}\n// fixed\n");
  const { unit } = loadState(repo);
  const delta = treeDelta(repo, unit.tree, snapshotTree(repo));
  assert.deepEqual(delta, ["crates/pdo-run/src/b.rs"]);
  const { steps } = incrementalSteps({ plan, deltaPlan: unitPlan(delta), last: unit });
  assert.deepEqual(steps.map((s) => s.name), ["fmt", "tidy", "nextest"]);
  assert.match(steps[2].reason, /^failed on the last pass/);
  // Nothing more changed, the fix green: the next pass has nothing to run.
  const second = unitPass({ tree: snapshotTree(repo), toolchain: TOOLS, mergeBase: SHA, plan, skipped: [], results: new Map(steps.map((s) => [s.name, 0])) });
  assert.deepEqual(incrementalSteps({ plan, deltaPlan: null, last: second }).steps, []);
});

test("fixture: a SHA recorded green is recognised; a dirty tree is refused", (t) => {
  const { repo, write } = fixture(t);
  const sha = headSha(repo);
  assert.deepEqual(dirtyFiles(repo), []);
  saveState(repo, (s) => ({ ...s, greens: recordGreen(s.greens, { sha, level: "INTEGRATION", toolchain: TOOLS, at: "now" }) }));
  assert.ok(fs.existsSync(statePath(repo)));
  const ask = () => alreadyGreen({ level: "INTEGRATION", sha: headSha(repo), dirty: dirtyFiles(repo), toolchain: TOOLS, greens: loadState(repo).greens });
  assert.equal(ask().green.sha, sha);
  write("crates/pdo-kernel/src/a.rs", "pub fn a() { 1; }\n");
  assert.deepEqual(dirtyFiles(repo), ["crates/pdo-kernel/src/a.rs"]);
  assert.equal(ask().green, null);
  assert.match(ask().why, /not clean \(crates\/pdo-kernel\/src\/a\.rs\)/);
});

test("fixture: the state survives a garbled file, and a moved merge-base is told apart", (t) => {
  const { repo, git, write } = fixture(t);
  fs.mkdirSync(path.dirname(statePath(repo)), { recursive: true });
  fs.writeFileSync(statePath(repo), "{ not json");
  assert.deepEqual(loadState(repo), { unit: null, greens: [] });
  const first = headSha(repo);
  write("x.txt", "x");
  git("add", ".");
  git("commit", "-qm", "next");
  assert.equal(isAncestor(repo, first, headSha(repo)), true);
  assert.equal(isAncestor(repo, headSha(repo), first), false);
});
