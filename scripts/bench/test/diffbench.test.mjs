// The sequence of one diff bench, its effects faked: worktree, warm-up, diffs, cleanup.

import assert from "node:assert/strict";
import { test } from "node:test";
import { checkOutcome, runDiffBench } from "../lib/diffbench.mjs";
import { renderDiffTable, ticketSeconds } from "../lib/difftable.mjs";

const AFTER = "test:\n\t@SCOPE='$(SCOPE)' node scripts/gates/test.mjs\n";
const BEFORE = "scoped:\n\tnode s.mjs\ngate:\n\tnode g.mjs\n";

function fakeOps({ makefile = AFTER, codes = {}, applies = () => 0, free = 100 } = {}) {
  const calls = [];
  const ops = {
    now: () => "2026-12-19T00:00:00Z",
    load: () => 1,
    freeGb: () => free,
    readMakefile: () => makefile,
    addWorktree: async (ref) => (calls.push(`add ${ref}`), { dir: "/tmp/wt", sha: "4d5815b78aaa" }),
    removeWorktree: async (dir) => calls.push(`remove ${dir}`),
    shell: async (_dir, line) => (calls.push(`shell ${line.split(" ")[0]}`), 0),
    applyPatch: async (_dir, patch) => (calls.push(`apply ${patch.path}`), applies(patch)),
    run: async (_dir, m) => (calls.push(`run ${m.logId}`), { code: codes[m.logId] ?? 0, seconds: 60 }),
  };
  return { ops, calls };
}

const DIFFS = [
  { name: "front", patches: [{ kind: "file", path: "front.patch" }] },
  { name: "fix", patches: [{ kind: "file", path: "1.patch" }, { kind: "file", path: "2.patch" }] },
];

test("after the levels: warm-up once, each diff reset, applied, committed, checked; the worktree removed", async () => {
  const { ops, calls } = fakeOps({ codes: { "fix-prior": 2 } });
  const bench = await runDiffBench("HEAD", DIFFS, { ops, log: () => {}, e2ePort: 5400 });
  assert.equal(bench.levels, true);
  assert.deepEqual(bench.diffs[0].measures.map((m) => m.row), ["narrow", "ticket", "full", "again"]);
  const fix = bench.diffs[1].measures;
  assert.deepEqual(fix.map((m) => [m.row, m.outcome]), [
    ["prior", "failed as expected"],
    ["narrow", "ok"],
    ["ticket", "ok"],
    ["full", "ok"],
    ["again", "ok"],
  ]);
  assert.equal(fix[3].command, "make test SCOPE=FULL BASE=4d5815b78aaa E2E_PORT=5400");
  assert.equal(calls.filter((c) => c === "shell cd").length, 1, "one warm-up for every diff");
  assert.deepEqual(calls.slice(-1), ["remove /tmp/wt"]);
});

test("a patch that does not apply skips its diff, not the next ones", async () => {
  const { ops } = fakeOps({ makefile: BEFORE, applies: (p) => (p.path === "front.patch" ? 1 : 0) });
  const bench = await runDiffBench("48d07f9f", DIFFS, { ops, log: () => {} });
  assert.equal(bench.levels, false);
  assert.match(bench.diffs[0].measures[0].skipped, /does not apply/);
  assert.deepEqual(bench.diffs[1].measures.map((m) => m.row), ["prior", "narrow", "ticket", "again"]);
});

test("below the free disk needed, the checks left are skipped; the worktree still goes", async () => {
  const { ops, calls } = fakeOps({ free: 3 });
  const bench = await runDiffBench("HEAD", DIFFS.slice(0, 1), { ops, log: () => {}, minFreeGb: 25 });
  assert.ok(bench.diffs[0].measures.every((m) => /3 GB free/.test(m.skipped)));
  assert.ok(!calls.some((c) => c.startsWith("run")));
  assert.equal(calls.at(-1), "remove /tmp/wt");
});

test("a failed warm-up removes the worktree and says which line", async () => {
  const { ops, calls } = fakeOps();
  ops.shell = async () => 1;
  await assert.rejects(runDiffBench("HEAD", DIFFS, { ops, log: () => {} }), /warm-up failed: cd frontend/);
  assert.equal(calls.at(-1), "remove /tmp/wt");
});

test("the outcome of a check: the failing change must fail", () => {
  assert.equal(checkOutcome("prior", 0), "not caught");
  assert.equal(checkOutcome("prior", 2), "failed as expected");
  assert.equal(checkOutcome("ticket", 2), "failed (exit 2)");
});

test("the table: one row per check and diff, one column per ref, the loop total, the trade-off", async () => {
  const before = await runDiffBench("48d07f9f", DIFFS, { ops: fakeOps({ makefile: BEFORE }).ops, log: () => {} });
  const after = await runDiffBench("HEAD", DIFFS, { ops: fakeOps().ops, log: () => {} });
  const md = renderDiffTable([before, after], { cpus: 4, os: "Linux" });
  assert.match(md, /^\| Diff \| Check \| `48d07f9f` \(4d5815b7\) \| `HEAD` \(4d5815b7\) \|/);
  assert.match(md, /\| front \| Full check, E2E included \(FULL\) \| - \| `make test SCOPE=FULL/);
  assert.match(md, /\| fix \| Narrow check on the failing change \(before the fix\) \| `make scoped BASE=4d5815b78aaa`: 1 min 00 s \(not caught/);
  assert.match(md, /\| fix \| \*\*Implementer and tester\*\* .*\| \*\*3 min 00 s\*\* \|/);
  assert.match(md, /What a ticket no longer checks/);
  assert.equal(ticketSeconds({ measures: [{ row: "again", seconds: 9 }] }), null);
});
